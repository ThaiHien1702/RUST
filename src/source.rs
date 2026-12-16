use crate::frame::Frame;
use eframe::egui;
use ffmpeg_sidecar::child::FfmpegChild;
use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::{FfmpegEvent, LogLevel};
use ffmpeg_sidecar::iter::FfmpegIterator;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TEN_FFMPEG: &str = "ffmpeg.exe";
const LOI_THIEU_FFMPEG: &str = "Không tìm thấy ffmpeg.exe cạnh ứng dụng";
/// Số giây chờ trước khi thử kết nối lại.
const CHO_KET_NOI_LAI: u32 = 3;

/// Nguồn hình: webcam (theo tên), camera IP (địa chỉ RTSP), hoặc file video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SourceKind {
    Webcam(String),
    Rtsp(String),
    File(PathBuf),
}

impl SourceKind {
    /// Mô tả ngắn để ghi nhật ký.
    pub fn mo_ta(&self) -> String {
        match self {
            SourceKind::Webcam(ten) => format!("webcam {ten}"),
            SourceKind::Rtsp(dia_chi) => format!("camera IP {dia_chi}"),
            SourceKind::File(duong_dan) => format!("file {}", duong_dan.display()),
        }
    }
}

/// Các tham số đầu vào của ffmpeg cho từng loại nguồn.
pub fn ffmpeg_input_args(kind: &SourceKind) -> Vec<String> {
    match kind {
        SourceKind::Webcam(ten) => vec![
            "-f".to_owned(),
            "dshow".to_owned(),
            "-i".to_owned(),
            format!("video={ten}"),
        ],
        SourceKind::Rtsp(dia_chi) => vec![
            "-rtsp_transport".to_owned(),
            "tcp".to_owned(),
            "-i".to_owned(),
            dia_chi.clone(),
        ],
        // -re: phát đúng tốc độ thật; -stream_loop -1: hết file thì phát lại từ đầu.
        SourceKind::File(duong_dan) => vec![
            "-re".to_owned(),
            "-stream_loop".to_owned(),
            "-1".to_owned(),
            "-i".to_owned(),
            duong_dan.to_string_lossy().into_owned(),
        ],
    }
}

fn tim_ffmpeg() -> Option<PathBuf> {
    tim_tep_kem_theo(TEN_FFMPEG)
}

/// Tìm một file đi kèm ứng dụng (ffmpeg.exe, file mô hình…): cạnh file chạy của
/// ứng dụng trước, rồi tới thư mục hiện tại.
pub fn tim_tep_kem_theo(ten: &str) -> Option<PathBuf> {
    let canh_ung_dung = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|thu_muc| thu_muc.join(ten)));
    // Phải là đường dẫn đầy đủ: với tên trần "ffmpeg.exe", Windows chỉ tìm trong PATH
    // chứ không tìm ở thư mục hiện tại.
    let thu_muc_hien_tai = std::env::current_dir()
        .ok()
        .map(|thu_muc| thu_muc.join(ten));

    [canh_ung_dung, thu_muc_hien_tai]
        .into_iter()
        .flatten()
        .find(|duong_dan| duong_dan.is_file())
}

/// Hỏi ffmpeg danh sách webcam đang cắm vào máy.
pub fn list_webcams() -> anyhow::Result<Vec<String>> {
    let ffmpeg = tim_ffmpeg().ok_or_else(|| anyhow::anyhow!(LOI_THIEU_FFMPEG))?;

    let mut lenh = std::process::Command::new(ffmpeg);
    lenh.args([
        "-hide_banner",
        "-list_devices",
        "true",
        "-f",
        "dshow",
        "-i",
        "dummy",
    ]);
    an_cua_so_den(&mut lenh);

    // ffmpeg in danh sách ra stderr rồi thoát với mã lỗi (vì "dummy" không có thật).
    let ket_qua = lenh.output()?;
    Ok(parse_webcams(&String::from_utf8_lossy(&ket_qua.stderr)))
}

/// Không cho Windows bật một cửa sổ đen mỗi lần chạy ffmpeg.
#[cfg(windows)]
fn an_cua_so_den(lenh: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    lenh.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn an_cua_so_den(_lenh: &mut std::process::Command) {}

/// Lấy tên các thiết bị video từ những dòng dạng `[...] "Tên" (video)`.
fn parse_webcams(log: &str) -> Vec<String> {
    log.lines()
        .filter(|dong| dong.trim_end().ends_with("(video)"))
        .filter_map(|dong| {
            let dau = dong.find('"')?;
            let cuoi = dong.rfind('"')?;
            (cuoi > dau).then(|| dong[dau + 1..cuoi].to_owned())
        })
        .collect()
}

/// Một phiên ffmpeg đang chạy, cho ra từng hình.
struct FrameStream {
    events: FfmpegIterator,
    loi_cuoi: Option<String>,
}

impl FrameStream {
    fn open(ffmpeg: &Path, kind: &SourceKind) -> anyhow::Result<(FfmpegChild, FrameStream)> {
        let mut child = FfmpegCommand::new_with_path(ffmpeg)
            .create_no_window()
            .hide_banner()
            .args(ffmpeg_input_args(kind))
            .rawvideo()
            .spawn()?;
        let events = child.iter()?;
        Ok((
            child,
            FrameStream {
                events,
                loi_cuoi: None,
            },
        ))
    }

    /// Hình kế tiếp, hoặc `None` khi ffmpeg đã dừng.
    fn next_frame(&mut self) -> Option<Frame> {
        loop {
            match self.events.next()? {
                FfmpegEvent::OutputFrame(hinh) => {
                    // Hình thiếu byte thì bỏ qua, chờ hình sau.
                    if let Some(hinh) = Frame::from_raw(hinh.width, hinh.height, hinh.data) {
                        return Some(hinh);
                    }
                }
                FfmpegEvent::Error(loi)
                | FfmpegEvent::Log(LogLevel::Error | LogLevel::Fatal, loi) => {
                    self.loi_cuoi = Some(loi);
                }
                _ => {}
            }
        }
    }
}

/// Tình trạng của nguồn hình, gửi về giao diện mỗi khi thay đổi.
#[derive(Debug, Clone, PartialEq)]
pub enum SourceStatus {
    Connecting,
    Running,
    Disconnected {
        retry_in_secs: u32,
        reason: String,
    },
    /// Lỗi không tự khắc phục được; luồng đọc đã dừng.
    Error(String),
}

/// Tay cầm của luồng đọc hình. Hủy nó (hoặc gọi `stop`) thì luồng dừng và ffmpeg bị tắt.
pub struct ReaderHandle {
    pub frames: Receiver<Arc<Frame>>,
    pub status: Receiver<SourceStatus>,
    dung: Arc<AtomicBool>,
    tien_trinh: Arc<Mutex<Option<FfmpegChild>>>,
}

impl ReaderHandle {
    pub fn stop(&self) {
        self.dung.store(true, Ordering::Relaxed);
        tat_ffmpeg(&self.tien_trinh);
    }
}

impl Drop for ReaderHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn tat_ffmpeg(tien_trinh: &Mutex<Option<FfmpegChild>>) {
    let dang_chay = tien_trinh.lock().ok().and_then(|mut o| o.take());
    if let Some(mut child) = dang_chay {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Tạo luồng đọc hình. Mỗi hình được chia cho giao diện (qua `ReaderHandle`) và cho
/// luồng phân tích (đầu nhận thứ hai). Mất nguồn thì luồng tự thử lại mỗi 3 giây.
pub fn spawn_reader(kind: SourceKind, ctx: egui::Context) -> (ReaderHandle, Receiver<Arc<Frame>>) {
    let (gui_ui, nhan_ui) = sync_channel(1);
    let (gui_phan_tich, nhan_phan_tich) = sync_channel(1);
    let (gui_trang_thai, nhan_trang_thai) = channel();
    let dung = Arc::new(AtomicBool::new(false));
    let tien_trinh = Arc::new(Mutex::new(None));

    let tay_cam = ReaderHandle {
        frames: nhan_ui,
        status: nhan_trang_thai,
        dung: Arc::clone(&dung),
        tien_trinh: Arc::clone(&tien_trinh),
    };

    std::thread::spawn(move || {
        let bao = |trang_thai: SourceStatus| -> bool {
            let con_nguoi_nghe = gui_trang_thai.send(trang_thai).is_ok();
            ctx.request_repaint();
            con_nguoi_nghe
        };

        let Some(ffmpeg) = tim_ffmpeg() else {
            bao(SourceStatus::Error(LOI_THIEU_FFMPEG.to_owned()));
            return;
        };

        loop {
            if dung.load(Ordering::Relaxed) || !bao(SourceStatus::Connecting) {
                return;
            }

            let ly_do = match FrameStream::open(&ffmpeg, &kind) {
                Err(loi) => loi.to_string(),
                Ok((child, mut stream)) => {
                    if let Ok(mut o) = tien_trinh.lock() {
                        *o = Some(child);
                    }

                    let mut dang_chay = false;
                    while let Some(hinh) = stream.next_frame() {
                        if dung.load(Ordering::Relaxed) {
                            break;
                        }
                        if !dang_chay {
                            dang_chay = true;
                            bao(SourceStatus::Running);
                        }

                        let hinh = Arc::new(hinh);
                        // Bên nào chưa kịp lấy hình trước thì bỏ hình này, không chờ.
                        let _ = gui_phan_tich.try_send(Arc::clone(&hinh));
                        if let Err(TrySendError::Disconnected(_)) = gui_ui.try_send(hinh) {
                            dung.store(true, Ordering::Relaxed); // Giao diện đã đóng.
                            break;
                        }
                        ctx.request_repaint();
                    }

                    tat_ffmpeg(&tien_trinh);
                    stream
                        .loi_cuoi
                        .unwrap_or_else(|| "nguồn hình ngừng gửi hình".to_owned())
                }
            };

            // Đếm ngược rồi thử lại.
            for con_lai in (1..=CHO_KET_NOI_LAI).rev() {
                if dung.load(Ordering::Relaxed) {
                    return;
                }
                let trang_thai = SourceStatus::Disconnected {
                    retry_in_secs: con_lai,
                    reason: ly_do.clone(),
                };
                if !bao(trang_thai) {
                    return;
                }
                ngu_co_kiem_tra(&dung, &gui_trang_thai);
            }
        }
    });

    (tay_cam, nhan_phan_tich)
}

/// Ngủ 1 giây, nhưng thức dậy sớm nếu được yêu cầu dừng.
fn ngu_co_kiem_tra(dung: &AtomicBool, _giu: &Sender<SourceStatus>) {
    for _ in 0..10 {
        if dung.load(Ordering::Relaxed) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tham_so_webcam() {
        let kind = SourceKind::Webcam("1080P Web Camera".to_owned());
        assert_eq!(
            ffmpeg_input_args(&kind),
            ["-f", "dshow", "-i", "video=1080P Web Camera"]
        );
    }

    #[test]
    fn ten_webcam_co_dau_va_ngoac_kep_van_la_mot_tham_so() {
        let kind = SourceKind::Webcam("Máy ảnh \"A\"".to_owned());
        let tham_so = ffmpeg_input_args(&kind);
        assert_eq!(tham_so.len(), 4);
        assert_eq!(tham_so[3], "video=Máy ảnh \"A\"");
    }

    #[test]
    fn tham_so_rtsp() {
        let kind = SourceKind::Rtsp("rtsp://10.0.0.5/s1".to_owned());
        assert_eq!(
            ffmpeg_input_args(&kind),
            ["-rtsp_transport", "tcp", "-i", "rtsp://10.0.0.5/s1"]
        );
    }

    #[test]
    fn tham_so_file() {
        let kind = SourceKind::File(PathBuf::from("a.mp4"));
        assert_eq!(
            ffmpeg_input_args(&kind),
            ["-re", "-stream_loop", "-1", "-i", "a.mp4"]
        );
    }

    #[test]
    fn doc_danh_sach_webcam() {
        let log = concat!(
            "[in#0 @ 00000251f3362e80] \"1080P Web Camera\" (video)\n",
            "[in#0 @ 00000251f3362e80]   Alternative name \"@device_pnp_\\\\?\\usb#vid_2bdf\"\n",
            "[in#0 @ 00000251f3362e80] \"Microphone (1080P Web Camera-Audio)\" (audio)\n",
            "[in#0 @ 00000251f3362e80] \"Máy ảnh \"B\"\" (video)\r\n",
        );
        assert_eq!(parse_webcams(log), ["1080P Web Camera", "Máy ảnh \"B\""]);
    }

    #[test]
    fn khong_co_webcam() {
        assert!(parse_webcams("Error opening input file dummy.\n").is_empty());
    }

    /// Chạy luồng đọc thật với một file không tồn tại: phải báo mất kết nối chứ không văng.
    /// Bỏ qua nếu máy chạy kiểm thử không có ffmpeg.exe.
    #[test]
    fn nguon_khong_ton_tai_bao_mat_ket_noi() {
        if tim_ffmpeg().is_none() {
            return;
        }
        let kind = SourceKind::File(PathBuf::from("khong_co_file_nay.mp4"));
        let (tay_cam, _hinh_phan_tich) = spawn_reader(kind, egui::Context::default());

        let mut da_thay = Vec::new();
        while let Ok(trang_thai) = tay_cam.status.recv_timeout(Duration::from_secs(10)) {
            let mat_ket_noi = matches!(trang_thai, SourceStatus::Disconnected { .. });
            da_thay.push(trang_thai);
            if mat_ket_noi {
                break;
            }
        }
        tay_cam.stop();

        assert_eq!(da_thay.first(), Some(&SourceStatus::Connecting));
        match da_thay.last() {
            Some(SourceStatus::Disconnected {
                retry_in_secs: 3,
                reason,
            }) => {
                // Lý do phải đến từ ffmpeg (không mở được file), không phải do không chạy được ffmpeg.
                assert!(!reason.contains("program not found"), "{reason}");
            }
            khac => panic!("mong đợi mất kết nối, nhận được {khac:?}"),
        }
        assert!(tay_cam.frames.try_recv().is_err());
    }

    /// Chạy cả đường thật: ffmpeg tạo một video thử, luồng đọc phải đưa ra hình đúng kích thước.
    #[test]
    fn doc_duoc_hinh_tu_file_video() {
        let Some(ffmpeg) = tim_ffmpeg() else {
            return;
        };
        let tam = tempfile::tempdir().unwrap();
        let video = tam.path().join("thu.mp4");
        let tao_video = std::process::Command::new(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=2:size=320x240:rate=10")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&video)
            .status()
            .unwrap();
        assert!(tao_video.success());

        let (tay_cam, _hinh_phan_tich) =
            spawn_reader(SourceKind::File(video), egui::Context::default());
        let hinh = tay_cam.frames.recv_timeout(Duration::from_secs(15));
        let trang_thai: Vec<SourceStatus> = tay_cam.status.try_iter().collect();
        tay_cam.stop();

        let hinh = hinh.expect("không nhận được hình nào");
        assert_eq!((hinh.width, hinh.height), (320, 240));
        assert!(trang_thai.contains(&SourceStatus::Running));
    }
}
