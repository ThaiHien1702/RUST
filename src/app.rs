use crate::analysis::{self, AI_CU_SAU, Command, Event};
use crate::blob::Blob;
use crate::capture::{DaChup, NoiLuu};
use crate::config::Config;
use crate::detect::decode::Detection;
use crate::detect::{self, ObjectCounter, coco};
use crate::line::Line;
use crate::motion::{MASK_H, MASK_W};
use crate::source::{self, ReaderHandle, SourceKind, SourceStatus};
use crate::storage::{self, CaptureKind, LimitOutcome, Usage};
use crate::track::Track;
use eframe::egui;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const TEP_CAU_HINH: &str = "config.toml";
const TEP_SU_KIEN: &str = "events.csv";
const TEP_QUA_VACH: &str = "crossings.csv";
const TEP_SO_DEM: &str = "counts.csv";
const SO_DONG_NHAT_KY: usize = 50;
/// Chờ bấy lâu sau lần đổi cài đặt cuối rồi mới ghi file, để kéo thanh trượt không ghi liên tục.
const CHO_TRUOC_KHI_LUU: Duration = Duration::from_millis(500);
const MAU_LOI: egui::Color32 = egui::Color32::from_rgb(200, 40, 40);
/// Màu tô vùng chuyển động: đỏ, trong suốt một phần để vẫn nhìn thấy hình bên dưới.
const MAU_VUNG_CHUYEN_DONG: [u8; 4] = [255, 0, 0, 110];
const MAU_KHUNG_CUM: egui::Color32 = egui::Color32::from_rgb(255, 220, 0);
const MAU_VACH: egui::Color32 = egui::Color32::from_rgb(0, 230, 120);
/// Khung của loại vật đang đếm, và khung mờ hơn cho các loại khác.
const MAU_VAT_DANG_DEM: egui::Color32 = egui::Color32::from_rgb(0, 200, 255);
const MAU_VAT_KHAC: egui::Color32 = egui::Color32::from_rgb(190, 190, 190);
/// Vạch ngắn hơn bấy nhiêu (toạ độ 0–1) thì coi là bấm nhầm.
const VACH_NGAN_NHAT: f32 = 0.05;
/// Độ dài mũi tên chỉ chiều "Vào", theo toạ độ 0–1.
const DAI_MUI_TEN: f32 = 0.08;

/// Tình trạng của phần đếm bằng AI.
enum TrangThaiAi {
    DangNap(Receiver<Result<ObjectCounter, String>>),
    /// Mô hình dùng chung: mỗi lần kết nối, luồng phân tích nhận một tay cầm tới nó.
    SanSang(Arc<Mutex<ObjectCounter>>),
    /// Phần đếm tắt, kèm câu giải thích hiện cho người dùng.
    Tat(String),
}

/// Người dùng đang ở bước nào của việc vẽ vạch.
#[derive(Clone, Copy, PartialEq)]
enum VeVach {
    Khong,
    ChoDiemDau,
    /// Đã bấm điểm đầu (toạ độ 0–1), đang chờ điểm cuối.
    ChoDiemCuoi((f32, f32)),
}

/// Liên lạc với các luồng nền, có từ lúc bấm "Kết nối". Hủy nó là ngắt nguồn hình.
struct KetNoi {
    doc: ReaderHandle,
    su_kien: Receiver<Event>,
    lenh: Sender<Command>,
    trang_thai: SourceStatus,
    /// Đã ghi nhật ký cho lần mất kết nối này chưa, để không ghi lại mỗi lần thử lại.
    da_bao_mat_ket_noi: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum LoaiNguon {
    Webcam,
    Rtsp,
    File,
}

impl LoaiNguon {
    fn ten(self) -> &'static str {
        match self {
            LoaiNguon::Webcam => "Webcam",
            LoaiNguon::Rtsp => "Camera IP",
            LoaiNguon::File => "File video",
        }
    }
}

pub struct CamCountApp {
    cau_hinh: Config,
    cau_hinh_doi_luc: Option<Instant>,

    // Phần chọn nguồn hình trên thanh trên.
    loai_nguon: LoaiNguon,
    ten_webcam: String,
    dia_chi_rtsp: String,
    duong_dan_file: String,
    danh_sach_webcam: Vec<String>,
    dang_tim_webcam: Option<Receiver<Result<Vec<String>, String>>>,
    ai: TrangThaiAi,

    ket_noi: Option<KetNoi>,
    texture: Option<egui::TextureHandle>,
    /// Bật thì luồng phân tích gửi mặt nạ về và nó được tô đỏ lên hình.
    hien_vung_chuyen_dong: bool,
    lop_phu: Option<egui::TextureHandle>,
    /// Các cụm chuyển động của hình gần nhất, để vẽ khung.
    cac_cum: Vec<Blob>,
    /// Các vật đang theo dõi, để ghi số định danh lên hình.
    cac_vat: Vec<Track>,
    /// Các vật mô hình AI tìm thấy ở lần chạy gần nhất, trên hình cỡ `co_hinh_ai`.
    vat_ai: Vec<Detection>,
    co_hinh_ai: (u32, u32),
    /// Lúc nhận kết quả AI gần nhất; `None` = chưa có hoặc đã bỏ.
    ai_luc: Option<Instant>,
    ai_ms: f32,
    /// Số đếm đã lọc nhấp nháy do luồng phân tích báo về; `None` = chưa có.
    so_on_dinh: Option<usize>,
    loi_ai: Option<String>,
    ve_vach: VeVach,
    /// Số vật đã qua vạch, theo báo cáo gần nhất của luồng phân tích.
    so_vao: u64,
    so_ra: u64,
    nhat_ky: VecDeque<String>,
    canh_bao: Option<String>,

    dang_chuyen_dong: bool,
    ti_le: f32,
    dung_luong: Usage,

    so_hinh: u32,
    moc: Instant,
    hinh_moi_giay: f32,
}

impl CamCountApp {
    pub fn new(cau_hinh: Config, thong_bao: Option<String>, ctx: &egui::Context) -> CamCountApp {
        let hom_nay = chrono::Local::now().date_naive();
        let dung_luong =
            storage::usage(Path::new(&cau_hinh.capture_dir), hom_nay).unwrap_or_default();

        let mut ten_webcam = String::new();
        let mut dia_chi_rtsp = String::new();
        let mut duong_dan_file = String::new();
        let loai_nguon = match &cau_hinh.source {
            SourceKind::Webcam(ten) => {
                ten_webcam = ten.clone();
                LoaiNguon::Webcam
            }
            SourceKind::Rtsp(dia_chi) => {
                dia_chi_rtsp = dia_chi.clone();
                LoaiNguon::Rtsp
            }
            SourceKind::File(duong_dan) => {
                duong_dan_file = duong_dan.to_string_lossy().into_owned();
                LoaiNguon::File
            }
        };

        let mut app = CamCountApp {
            cau_hinh,
            cau_hinh_doi_luc: None,
            loai_nguon,
            ten_webcam,
            dia_chi_rtsp,
            duong_dan_file,
            danh_sach_webcam: Vec::new(),
            dang_tim_webcam: None,
            ai: nap_mo_hinh(ctx),
            ket_noi: None,
            texture: None,
            hien_vung_chuyen_dong: false,
            lop_phu: None,
            cac_cum: Vec::new(),
            cac_vat: Vec::new(),
            vat_ai: Vec::new(),
            co_hinh_ai: (0, 0),
            ai_luc: None,
            ai_ms: 0.0,
            so_on_dinh: None,
            loi_ai: None,
            ve_vach: VeVach::Khong,
            so_vao: 0,
            so_ra: 0,
            nhat_ky: VecDeque::new(),
            canh_bao: None,
            dang_chuyen_dong: false,
            ti_le: 0.0,
            dung_luong,
            so_hinh: 0,
            moc: Instant::now(),
            hinh_moi_giay: 0.0,
        };
        if let Some(thong_bao) = thong_bao {
            app.ghi_nhat_ky(thong_bao);
        }
        app.tim_webcam(ctx);
        app
    }

    fn noi_luu(&self) -> NoiLuu {
        NoiLuu {
            thu_muc_anh: PathBuf::from(&self.cau_hinh.capture_dir),
            tep_su_kien: PathBuf::from(TEP_SU_KIEN),
            tep_qua_vach: PathBuf::from(TEP_QUA_VACH),
            tep_so_dem: PathBuf::from(TEP_SO_DEM),
            gioi_han_byte: self.cau_hinh.max_capture_bytes,
        }
    }

    /// Hỏi danh sách webcam ở một luồng riêng, vì việc này mất gần một giây.
    fn tim_webcam(&mut self, ctx: &egui::Context) {
        let (gui, nhan) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let ket_qua = source::list_webcams().map_err(|loi| loi.to_string());
            let _ = gui.send(ket_qua);
            ctx.request_repaint();
        });
        self.dang_tim_webcam = Some(nhan);
    }

    /// Nguồn hình theo những gì đang chọn trên thanh trên, hoặc lý do chưa kết nối được.
    fn nguon_dang_chon(&self) -> Result<SourceKind, &'static str> {
        match self.loai_nguon {
            LoaiNguon::Webcam if self.ten_webcam.trim().is_empty() => Err("Chưa chọn webcam"),
            LoaiNguon::Webcam => Ok(SourceKind::Webcam(self.ten_webcam.clone())),
            LoaiNguon::Rtsp if self.dia_chi_rtsp.trim().is_empty() => {
                Err("Chưa nhập địa chỉ camera IP")
            }
            LoaiNguon::Rtsp => Ok(SourceKind::Rtsp(self.dia_chi_rtsp.trim().to_owned())),
            LoaiNguon::File if self.duong_dan_file.trim().is_empty() => Err("Chưa chọn file video"),
            LoaiNguon::File => Ok(SourceKind::File(PathBuf::from(self.duong_dan_file.trim()))),
        }
    }

    /// Khởi động luồng đọc hình và luồng phân tích.
    fn ket_noi(&mut self, ctx: &egui::Context) {
        let nguon = match self.nguon_dang_chon() {
            Ok(nguon) => nguon,
            Err(ly_do) => {
                self.ghi_nhat_ky(ly_do.to_owned());
                return;
            }
        };
        if nguon != self.cau_hinh.source {
            self.cau_hinh.source = nguon.clone();
            self.danh_dau_cau_hinh_doi();
        }

        let (doc, hinh_phan_tich) = source::spawn_reader(nguon.clone(), ctx.clone());
        let (gui_lenh, nhan_lenh) = channel();
        let (gui_su_kien, nhan_su_kien) = channel();
        analysis::spawn(
            hinh_phan_tich,
            nhan_lenh,
            gui_su_kien,
            self.noi_luu(),
            ctx.clone(),
        );

        self.ket_noi = Some(KetNoi {
            doc,
            su_kien: nhan_su_kien,
            lenh: gui_lenh,
            trang_thai: SourceStatus::Connecting,
            da_bao_mat_ket_noi: false,
        });

        // Gửi các cài đặt hiện tại xuống luồng phân tích.
        self.gui_lenh(Command::SetSensitivity(self.cau_hinh.sensitivity));
        self.gui_lenh(Command::SetAutoCapture(self.cau_hinh.auto_capture));
        self.gui_lenh(Command::SetCooldown(Duration::from_secs(
            self.cau_hinh.cooldown_secs,
        )));
        self.gui_lenh(Command::SetShowMask(self.hien_vung_chuyen_dong));
        // Luồng phân tích mới bắt đầu từ 0: đưa vạch và số đang có xuống để đếm tiếp.
        self.gui_lenh(Command::SetCaptureOnCross(self.cau_hinh.capture_on_cross));
        self.gui_lenh(Command::SetLineByAi(self.cau_hinh.line_by_ai));
        self.gui_lenh(Command::SetLine(self.vach()));
        self.gui_lenh(Command::RestoreCount {
            vao: self.so_vao,
            ra: self.so_ra,
        });
        self.loi_ai = None;
        self.giao_mo_hinh();
        self.gui_lenh(Command::SetCountClass(self.cau_hinh.count_class));
        self.gui_lenh(Command::SetCaptureOnCount(self.cau_hinh.capture_on_count));
        self.gui_lenh(Command::SetAiEnabled(self.cau_hinh.ai_enabled));
        self.ghi_nhat_ky(format!("Kết nối tới {}", nguon.mo_ta()));
    }

    fn ngat(&mut self) {
        self.ket_noi = None; // Hủy tay cầm → luồng đọc dừng, ffmpeg bị tắt.
        self.texture = None;
        self.lop_phu = None;
        self.cac_cum.clear();
        self.cac_vat.clear();
        self.bo_ket_qua_ai();
        self.dang_chuyen_dong = false;
        self.ti_le = 0.0;
        self.hinh_moi_giay = 0.0;
        self.ghi_nhat_ky("Đã ngắt nguồn hình".to_owned());
    }

    /// Đưa mô hình AI (nếu đã nạp xong) cho luồng phân tích đang chạy.
    fn giao_mo_hinh(&self) {
        if let TrangThaiAi::SanSang(mo_hinh) = &self.ai {
            self.gui_lenh(Command::SetDetector(Box::new(mo_hinh.clone())));
        }
    }

    /// Mô hình đã nạp, đang bật và chưa gặp lỗi.
    fn ai_dang_chay(&self) -> bool {
        matches!(self.ai, TrangThaiAi::SanSang(_))
            && self.cau_hinh.ai_enabled
            && self.loi_ai.is_none()
    }

    fn bo_ket_qua_ai(&mut self) {
        self.vat_ai.clear();
        self.ai_luc = None;
        self.so_on_dinh = None;
    }

    /// Kết quả AI còn mới và nguồn hình đang chạy thì mới đáng tin.
    fn ket_qua_ai_con_moi(&self) -> bool {
        self.dang_co_hinh() && self.ai_luc.is_some_and(|luc| luc.elapsed() < AI_CU_SAU)
    }

    /// Số vật ổn định thuộc loại đang chọn; `None` khi không có kết quả đáng tin
    /// hoặc số chưa giữ nguyên đủ lâu.
    fn so_dang_co(&self) -> Option<usize> {
        if self.ket_qua_ai_con_moi() {
            self.so_on_dinh
        } else {
            None
        }
    }

    fn vach(&self) -> Option<Line> {
        self.cau_hinh.line.map(Line::from_array)
    }

    /// Đặt vạch mới (hoặc bỏ vạch). Số đếm về 0 vì số cũ thuộc về vạch cũ.
    fn dat_vach(&mut self, vach: Option<Line>) {
        self.cau_hinh.line = vach.map(Line::to_array);
        self.so_vao = 0;
        self.so_ra = 0;
        self.gui_lenh(Command::SetLine(vach));
        self.danh_dau_cau_hinh_doi();
    }

    fn dang_co_hinh(&self) -> bool {
        matches!(
            &self.ket_noi,
            Some(KetNoi {
                trang_thai: SourceStatus::Running,
                ..
            })
        )
    }

    fn gui_lenh(&self, lenh: Command) {
        if let Some(ket_noi) = &self.ket_noi {
            let _ = ket_noi.lenh.send(lenh);
        }
    }

    fn ghi_nhat_ky(&mut self, noi_dung: String) {
        let gio = chrono::Local::now().format("%H:%M:%S");
        self.nhat_ky.push_back(format!("{gio} {noi_dung}"));
        if self.nhat_ky.len() > SO_DONG_NHAT_KY {
            self.nhat_ky.pop_front();
        }
    }

    /// Đánh dấu cài đặt vừa đổi; file sẽ được ghi sau một lúc.
    fn danh_dau_cau_hinh_doi(&mut self) {
        self.cau_hinh_doi_luc = Some(Instant::now());
    }

    fn luu_cau_hinh_neu_can(&mut self, ctx: &egui::Context) {
        let Some(doi_luc) = self.cau_hinh_doi_luc else {
            return;
        };
        if doi_luc.elapsed() < CHO_TRUOC_KHI_LUU {
            ctx.request_repaint_after(CHO_TRUOC_KHI_LUU);
            return;
        }
        self.cau_hinh_doi_luc = None;
        if let Err(loi) = self.cau_hinh.save(Path::new(TEP_CAU_HINH)) {
            self.ghi_nhat_ky(format!("Không lưu được cài đặt: {loi}"));
        }
    }

    /// Lấy hình mới, trạng thái và các sự kiện từ luồng nền. Không bao giờ chờ.
    fn nhan_du_lieu(&mut self, ctx: &egui::Context) {
        self.nhan_danh_sach_webcam();
        self.nhan_mo_hinh();

        let mut hinh_moi = None;
        let mut su_kien_moi = Vec::new();
        let mut trang_thai_moi = Vec::new();
        if let Some(ket_noi) = &self.ket_noi {
            hinh_moi = ket_noi.doc.frames.try_recv().ok();
            su_kien_moi.extend(ket_noi.su_kien.try_iter());
            trang_thai_moi.extend(ket_noi.doc.status.try_iter());
        }

        for trang_thai in trang_thai_moi {
            self.doi_trang_thai(trang_thai);
        }

        if let Some(hinh) = hinh_moi {
            let anh =
                egui::ColorImage::from_rgb([hinh.width as usize, hinh.height as usize], &hinh.rgb);
            match &mut self.texture {
                Some(texture) => texture.set(anh, egui::TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture("camera", anh, egui::TextureOptions::LINEAR))
                }
            }
            self.so_hinh += 1;
        }

        for su_kien in su_kien_moi {
            match su_kien {
                Event::Motion { moving, ratio } => {
                    self.dang_chuyen_dong = moving;
                    self.ti_le = ratio;
                }
                Event::Captured { kind, result } => self.xu_ly_da_chup(kind, result),
                Event::Mask(mat_na) => self.nhan_mat_na(ctx, &mat_na),
                Event::Objects {
                    cac_vat,
                    rong,
                    cao,
                    mat_ms,
                    loai,
                    on_dinh,
                } => {
                    // Kết quả có thể tới muộn, sau khi người dùng đã tắt AI.
                    if self.cau_hinh.ai_enabled {
                        // Tương tự, số của loại cũ có thể tới sau khi đã đổi loại.
                        self.so_on_dinh = on_dinh.filter(|_| loai == self.cau_hinh.count_class);
                        self.vat_ai = cac_vat;
                        self.co_hinh_ai = (rong, cao);
                        self.ai_luc = Some(Instant::now());
                        self.ai_ms = mat_ms;
                    }
                }
                Event::CountLogFailed(loi) => {
                    self.ghi_nhat_ky(format!("Không ghi được {TEP_SO_DEM}: {loi}"));
                }
                Event::AiFailed(loi) => {
                    self.ghi_nhat_ky(format!("Mô hình AI gặp lỗi và đã dừng: {loi}"));
                    self.loi_ai = Some(loi);
                    self.bo_ket_qua_ai();
                }
                Event::CrossingLogFailed(loi) => {
                    self.ghi_nhat_ky(format!("Không ghi được {TEP_QUA_VACH}: {loi}"));
                }
                Event::Count { vao, ra } => {
                    self.so_vao = vao;
                    self.so_ra = ra;
                }
                Event::Tracks(cac_vat) => {
                    if self.hien_vung_chuyen_dong {
                        self.cac_vat = cac_vat;
                    }
                }
                Event::Blobs(cac_cum) => {
                    if self.hien_vung_chuyen_dong {
                        self.cac_cum = cac_cum;
                    }
                }
            }
        }

        let da_qua = self.moc.elapsed().as_secs_f32();
        if da_qua >= 1.0 {
            self.hinh_moi_giay = self.so_hinh as f32 / da_qua;
            self.so_hinh = 0;
            self.moc = Instant::now();
        }
    }

    /// Đổi mặt nạ thành một tấm ảnh trong suốt, chỗ có chuyển động thì đỏ.
    fn nhan_mat_na(&mut self, ctx: &egui::Context, mat_na: &[bool]) {
        // Mặt nạ có thể tới muộn, sau khi người dùng đã bỏ chọn ô hiển thị.
        if !self.hien_vung_chuyen_dong || mat_na.len() != MASK_W * MASK_H {
            return;
        }
        let anh = anh_tu_mat_na(mat_na);
        // NEAREST: phóng to giữ nguyên từng ô vuông, không làm nhoè mép.
        match &mut self.lop_phu {
            Some(lop_phu) => lop_phu.set(anh, egui::TextureOptions::NEAREST),
            None => {
                self.lop_phu =
                    Some(ctx.load_texture("vung_chuyen_dong", anh, egui::TextureOptions::NEAREST))
            }
        }
    }

    /// Xem luồng nạp mô hình đã xong chưa.
    fn nhan_mo_hinh(&mut self) {
        let TrangThaiAi::DangNap(nhan) = &self.ai else {
            return;
        };
        let Ok(ket_qua) = nhan.try_recv() else {
            return;
        };

        match ket_qua {
            Ok(bo_dem) => {
                self.ghi_nhat_ky(format!(
                    "Đã nạp {}: đầu vào {:?}, đầu ra {:?}",
                    detect::TEN_MO_HINH,
                    bo_dem.input_shape(),
                    bo_dem.output_shape()
                ));
                self.ai = TrangThaiAi::SanSang(Arc::new(Mutex::new(bo_dem)));
                // Nếu người dùng đã kết nối trước khi mô hình nạp xong thì giao luôn.
                self.giao_mo_hinh();
            }
            Err(loi) => {
                self.ghi_nhat_ky(format!("Phần đếm bằng AI đang tắt: {loi}"));
                self.ai = TrangThaiAi::Tat(loi);
            }
        }
    }

    fn nhan_danh_sach_webcam(&mut self) {
        let Some(nhan) = &self.dang_tim_webcam else {
            return;
        };
        let Ok(ket_qua) = nhan.try_recv() else {
            return;
        };
        self.dang_tim_webcam = None;

        match ket_qua {
            Ok(danh_sach) => {
                if danh_sach.is_empty() {
                    self.ghi_nhat_ky("Không tìm thấy webcam nào".to_owned());
                } else if self.ten_webcam.is_empty() {
                    self.ten_webcam = danh_sach[0].clone();
                }
                self.danh_sach_webcam = danh_sach;
            }
            Err(loi) => self.ghi_nhat_ky(format!("Không lấy được danh sách webcam: {loi}")),
        }
    }

    /// Ghi nhận trạng thái mới của nguồn hình; chỉ viết nhật ký khi chuyển sang loại khác.
    fn doi_trang_thai(&mut self, moi: SourceStatus) {
        let Some(ket_noi) = &mut self.ket_noi else {
            return;
        };
        let cu = std::mem::replace(&mut ket_noi.trang_thai, moi.clone());

        match moi {
            SourceStatus::Connecting => {}
            SourceStatus::Running => {
                ket_noi.da_bao_mat_ket_noi = false;
                if cu != SourceStatus::Running {
                    self.ghi_nhat_ky("Đã có hình".to_owned());
                }
            }
            SourceStatus::Disconnected { reason, .. } => {
                // Luồng đọc thử lại mỗi 3 giây; chỉ ghi nhật ký cho lần mất đầu tiên.
                let da_bao = std::mem::replace(&mut ket_noi.da_bao_mat_ket_noi, true);
                self.dang_chuyen_dong = false;
                self.ti_le = 0.0;
                self.lop_phu = None;
                self.cac_cum.clear();
                self.cac_vat.clear();
                self.bo_ket_qua_ai();
                if !da_bao {
                    self.ghi_nhat_ky(format!("Mất kết nối: {reason}. Đang tự thử lại…"));
                }
            }
            SourceStatus::Error(loi) => self.ghi_nhat_ky(format!("Lỗi: {loi}")),
        }
    }

    fn xu_ly_da_chup(&mut self, kind: CaptureKind, result: Result<DaChup, String>) {
        let nguon = match kind {
            CaptureKind::Motion => "Chuyển động",
            CaptureKind::Manual => "Chụp tay",
            CaptureKind::Cross => "Qua vạch",
            CaptureKind::Count => "Số đếm đổi",
        };

        let da_chup = match result {
            Ok(da_chup) => da_chup,
            Err(loi) => {
                self.ghi_nhat_ky(format!("{nguon} → lỗi khi lưu ảnh: {loi}"));
                self.dung_tu_chup("Không lưu được ảnh. Đã tắt tự chụp.");
                return;
            }
        };

        self.dung_luong = da_chup.dung_luong;
        self.ghi_nhat_ky(format!("{nguon} → đã lưu {}", ten_file(&da_chup.duong_dan)));

        match da_chup.gioi_han {
            LimitOutcome::Ok => {}
            LimitOutcome::Deleted(so_anh) => {
                self.ghi_nhat_ky(format!(
                    "Thư mục ảnh vượt giới hạn → đã xoá {so_anh} ảnh cũ nhất"
                ));
            }
            LimitOutcome::StillOver { deleted } => {
                if deleted > 0 {
                    self.ghi_nhat_ky(format!("Đã xoá {deleted} ảnh cũ nhất"));
                }
                self.dung_tu_chup("Thư mục ảnh đã đầy và chỉ còn ảnh dưới 1 giờ. Đã tắt tự chụp.");
            }
        }
    }

    /// Tắt tự chụp và hiện cảnh báo. Luồng phân tích đã tự tắt phía nó.
    fn dung_tu_chup(&mut self, ly_do: &str) {
        self.canh_bao = Some(ly_do.to_owned());
        if self.cau_hinh.auto_capture
            || self.cau_hinh.capture_on_cross
            || self.cau_hinh.capture_on_count
        {
            self.cau_hinh.auto_capture = false;
            self.cau_hinh.capture_on_cross = false;
            self.cau_hinh.capture_on_count = false;
            self.ghi_nhat_ky(ly_do.to_owned());
        }
    }

    fn ve_thanh_tren(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("thanh_tren").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let da_ket_noi = self.ket_noi.is_some();

                // Đang kết nối thì khoá phần chọn nguồn; muốn đổi phải bấm "Ngắt" trước.
                ui.add_enabled_ui(!da_ket_noi, |ui| self.ve_chon_nguon(ui, ctx));

                if da_ket_noi {
                    if ui.button("Ngắt").clicked() {
                        self.ngat();
                    }
                } else if ui.button("Kết nối").clicked() {
                    self.ket_noi(ctx);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.ve_trang_thai(ui);
                });
            });
        });
    }

    fn ve_chon_nguon(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label("Nguồn:");
        egui::ComboBox::from_id_salt("loai_nguon")
            .selected_text(self.loai_nguon.ten())
            .show_ui(ui, |ui| {
                for loai in [LoaiNguon::Webcam, LoaiNguon::Rtsp, LoaiNguon::File] {
                    ui.selectable_value(&mut self.loai_nguon, loai, loai.ten());
                }
            });

        match self.loai_nguon {
            LoaiNguon::Webcam => {
                let dang_hien = if self.ten_webcam.is_empty() {
                    "(chưa có webcam)"
                } else {
                    self.ten_webcam.as_str()
                };
                egui::ComboBox::from_id_salt("ten_webcam")
                    .width(220.0)
                    .selected_text(dang_hien)
                    .show_ui(ui, |ui| {
                        for ten in &self.danh_sach_webcam {
                            ui.selectable_value(&mut self.ten_webcam, ten.clone(), ten);
                        }
                    });

                let dang_tim = self.dang_tim_webcam.is_some();
                if ui
                    .add_enabled(!dang_tim, egui::Button::new("Tìm lại"))
                    .on_hover_text("Tìm lại các webcam đang cắm vào máy")
                    .clicked()
                {
                    self.tim_webcam(ctx);
                }
            }
            LoaiNguon::Rtsp => {
                ui.add(
                    egui::TextEdit::singleline(&mut self.dia_chi_rtsp)
                        .desired_width(300.0)
                        .hint_text("rtsp://tên:mật_khẩu@địa_chỉ/đường_dẫn"),
                );
            }
            LoaiNguon::File => {
                ui.add(
                    egui::TextEdit::singleline(&mut self.duong_dan_file)
                        .desired_width(260.0)
                        .hint_text("Đường dẫn file video"),
                );
                if ui.button("Chọn file…").clicked() {
                    let da_chon = rfd::FileDialog::new()
                        .add_filter("Video", &["mp4", "avi", "mkv", "mov", "wmv"])
                        .pick_file();
                    if let Some(duong_dan) = da_chon {
                        self.duong_dan_file = duong_dan.to_string_lossy().into_owned();
                    }
                }
            }
        }
    }

    fn ve_trang_thai(&self, ui: &mut egui::Ui) {
        let Some(ket_noi) = &self.ket_noi else {
            ui.label("○ Chưa kết nối");
            return;
        };
        match &ket_noi.trang_thai {
            SourceStatus::Connecting => {
                ui.label("◌ Đang kết nối…");
            }
            SourceStatus::Running => {
                ui.label(format!("● Đang chạy · {:.0} hình/giây", self.hinh_moi_giay));
            }
            SourceStatus::Disconnected { retry_in_secs, .. } => {
                ui.colored_label(
                    MAU_LOI,
                    format!("Mất kết nối — thử lại sau {retry_in_secs}s"),
                );
            }
            SourceStatus::Error(loi) => {
                ui.colored_label(MAU_LOI, format!("Lỗi: {loi}"));
            }
        }
    }

    fn ve_cai_dat(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("cai_dat")
            .resizable(false)
            .exact_width(230.0)
            .show(ctx, |ui| {
                ui.heading("Chuyển động");

                if ui
                    .checkbox(&mut self.cau_hinh.auto_capture, "Tự chụp")
                    .changed()
                {
                    self.gui_lenh(Command::SetAutoCapture(self.cau_hinh.auto_capture));
                    if self.cau_hinh.auto_capture {
                        self.canh_bao = None;
                    }
                    self.danh_dau_cau_hinh_doi();
                }

                ui.label("Ngưỡng (% hình thay đổi)");
                let mut phan_tram = self.cau_hinh.sensitivity * 100.0;
                if ui
                    .add(egui::Slider::new(&mut phan_tram, 0.5..=20.0))
                    .changed()
                {
                    self.cau_hinh.sensitivity = phan_tram / 100.0;
                    self.gui_lenh(Command::SetSensitivity(self.cau_hinh.sensitivity));
                    self.danh_dau_cau_hinh_doi();
                }

                ui.horizontal(|ui| {
                    ui.label("Nghỉ (giây)");
                    if ui
                        .add(egui::DragValue::new(&mut self.cau_hinh.cooldown_secs).range(1..=600))
                        .changed()
                    {
                        self.gui_lenh(Command::SetCooldown(Duration::from_secs(
                            self.cau_hinh.cooldown_secs,
                        )));
                        self.danh_dau_cau_hinh_doi();
                    }
                });

                if ui
                    .checkbox(&mut self.hien_vung_chuyen_dong, "Hiện vùng chuyển động")
                    .changed()
                {
                    self.gui_lenh(Command::SetShowMask(self.hien_vung_chuyen_dong));
                    if !self.hien_vung_chuyen_dong {
                        self.lop_phu = None;
                        self.cac_cum.clear();
                        self.cac_vat.clear();
                    }
                }

                ui.separator();
                if !self.dang_co_hinh() {
                    // Không có hình thì không khẳng định gì về chuyển động.
                    ui.label("Đang thay đổi: —");
                    ui.label("—");
                } else {
                    ui.label(format!("Đang thay đổi: {:.1}%", self.ti_le * 100.0));
                    if self.dang_chuyen_dong {
                        ui.colored_label(MAU_LOI, "CÓ CHUYỂN ĐỘNG");
                    } else {
                        ui.label("Yên");
                    }
                }

                ui.separator();
                ui.heading("Qua vạch");
                self.ve_khung_qua_vach(ui);

                ui.separator();
                ui.heading("Đếm bằng AI");
                self.ve_khung_ai(ui);

                ui.separator();
                ui.heading("Lưu trữ");
                ui.label(format!("Ảnh hôm nay: {}", self.dung_luong.today));
                ui.label(format!(
                    "Dung lượng: {} / {}",
                    doc_dung_luong(self.dung_luong.bytes),
                    doc_dung_luong(self.cau_hinh.max_capture_bytes)
                ));

                if let Some(canh_bao) = &self.canh_bao {
                    ui.separator();
                    ui.colored_label(MAU_LOI, canh_bao);
                }
            });
    }

    /// Trạng thái mô hình, ô bật/tắt, ô chọn loại vật và số đang có.
    fn ve_khung_ai(&mut self, ui: &mut egui::Ui) {
        match &self.ai {
            TrangThaiAi::DangNap(_) => {
                ui.label("Đang nạp mô hình…");
                return;
            }
            TrangThaiAi::Tat(ly_do) => {
                ui.colored_label(MAU_LOI, format!("{ly_do} — phần đếm đang tắt"));
                return;
            }
            TrangThaiAi::SanSang(_) => {}
        }

        if ui
            .checkbox(&mut self.cau_hinh.ai_enabled, "Bật đếm bằng AI")
            .on_hover_text("Chạy mô hình liên tục, tốn CPU hơn")
            .changed()
        {
            self.gui_lenh(Command::SetAiEnabled(self.cau_hinh.ai_enabled));
            if !self.cau_hinh.ai_enabled {
                self.bo_ket_qua_ai();
            }
            self.danh_dau_cau_hinh_doi();
        }

        let loai_cu = self.cau_hinh.count_class;
        ui.horizontal(|ui| {
            ui.label("Loại:");
            egui::ComboBox::from_id_salt("loai_vat")
                .width(150.0)
                .selected_text(coco::ten(self.cau_hinh.count_class))
                .show_ui(ui, |ui| {
                    for (so, ten) in coco::NAMES.iter().enumerate() {
                        ui.selectable_value(&mut self.cau_hinh.count_class, so, *ten);
                    }
                });
        });
        if self.cau_hinh.count_class != loai_cu {
            // Số của loại cũ không nói gì về loại mới.
            self.so_on_dinh = None;
            self.gui_lenh(Command::SetCountClass(self.cau_hinh.count_class));
            self.danh_dau_cau_hinh_doi();
        }

        if ui
            .checkbox(
                &mut self.cau_hinh.capture_on_count,
                "Chụp khi số đếm thay đổi",
            )
            .on_hover_text("Dùng chung thời gian nghỉ với tự chụp")
            .changed()
        {
            self.gui_lenh(Command::SetCaptureOnCount(self.cau_hinh.capture_on_count));
            if self.cau_hinh.capture_on_count {
                self.canh_bao = None;
            }
            self.danh_dau_cau_hinh_doi();
        }

        if let Some(loi) = &self.loi_ai {
            ui.colored_label(
                MAU_LOI,
                format!("Mô hình gặp lỗi: {loi}. Bấm Ngắt rồi Kết nối để thử lại."),
            );
            return;
        }

        // Không có kết quả đáng tin (mất hình, AI tắt, kết quả quá cũ) thì không đoán số.
        let con_moi = self.ket_qua_ai_con_moi();
        let so = match self.so_dang_co() {
            Some(so) => so.to_string(),
            // Có kết quả nhưng số chưa giữ nguyên đủ lâu.
            None if con_moi => "…".to_owned(),
            None => "—".to_owned(),
        };
        ui.label(
            egui::RichText::new(format!("Đang có: {so}"))
                .size(22.0)
                .strong(),
        );
        if con_moi {
            ui.label(format!("AI: {:.0} ms mỗi hình", self.ai_ms));
        }
        if self.ai_luc.is_some() {
            // Vẽ lại sau một lúc để số tự chuyển thành "—" khi kết quả hết mới.
            ui.ctx().request_repaint_after(AI_CU_SAU);
        }
    }

    /// Các nút vẽ vạch và số đếm Vào / Ra / Tổng.
    fn ve_khung_qua_vach(&mut self, ui: &mut egui::Ui) {
        let vach = self.vach();

        match self.ve_vach {
            VeVach::Khong => {
                ui.horizontal(|ui| {
                    let co_hinh = self.texture.is_some();
                    if ui
                        .add_enabled(co_hinh, egui::Button::new("Vẽ vạch"))
                        .on_disabled_hover_text("Cần có hình trực tiếp để vẽ vạch")
                        .clicked()
                    {
                        self.ve_vach = VeVach::ChoDiemDau;
                    }
                    if let Some(vach) = vach {
                        if ui
                            .button("Đổi chiều")
                            .on_hover_text("Đổi chiều \"Vào\". Số đếm về 0.")
                            .clicked()
                        {
                            self.dat_vach(Some(vach.reversed()));
                            self.ghi_nhat_ky("Đã đổi chiều vạch, số đếm về 0".to_owned());
                        }
                        if ui.button("Xoá").clicked() {
                            self.dat_vach(None);
                            self.ghi_nhat_ky("Đã xoá vạch đếm".to_owned());
                        }
                    }
                });
            }
            VeVach::ChoDiemDau | VeVach::ChoDiemCuoi(_) => {
                let huong_dan = if self.ve_vach == VeVach::ChoDiemDau {
                    "Bấm điểm ĐẦU của vạch trên hình"
                } else {
                    "Bấm điểm CUỐI của vạch trên hình"
                };
                ui.label(huong_dan);
                if ui.button("Huỷ (Esc)").clicked() {
                    self.ve_vach = VeVach::Khong;
                }
            }
        }

        if vach.is_none() {
            ui.label("Chưa vẽ vạch");
            return;
        }

        ui.label(format!("Vào: {}", self.so_vao));
        ui.label(format!("Ra: {}", self.so_ra));
        ui.label(format!("Tổng: {}", self.so_vao + self.so_ra));
        if !self.dang_co_hinh() {
            // Số cộng dồn vẫn giữ, nhưng nói rõ là đang không đếm.
            let ly_do = if self.ket_noi.is_some() {
                "Tạm dừng — mất kết nối"
            } else {
                "Tạm dừng — chưa kết nối"
            };
            ui.colored_label(MAU_LOI, ly_do);
        }
        let theo_ai_cu = self.cau_hinh.line_by_ai;
        ui.horizontal(|ui| {
            ui.label("Đếm theo:");
            ui.radio_value(&mut self.cau_hinh.line_by_ai, false, "Chuyển động")
                .on_hover_text("Mọi thứ chuyển động đi qua vạch đều được đếm");
            ui.radio_value(&mut self.cau_hinh.line_by_ai, true, "AI")
                .on_hover_text("Chỉ đếm vật thuộc loại đang chọn ở khung \"Đếm bằng AI\"");
        });
        if self.cau_hinh.line_by_ai != theo_ai_cu {
            self.gui_lenh(Command::SetLineByAi(self.cau_hinh.line_by_ai));
            self.danh_dau_cau_hinh_doi();
        }
        if self.cau_hinh.line_by_ai {
            if self.ai_dang_chay() {
                ui.label(format!("Chỉ đếm: {}", coco::ten(self.cau_hinh.count_class)));
            } else {
                ui.colored_label(MAU_LOI, "Tạm dừng — AI đang tắt");
            }
        }
        if ui
            .checkbox(
                &mut self.cau_hinh.capture_on_cross,
                "Chụp khi có vật qua vạch",
            )
            .on_hover_text("Dùng chung thời gian nghỉ với tự chụp")
            .changed()
        {
            self.gui_lenh(Command::SetCaptureOnCross(self.cau_hinh.capture_on_cross));
            if self.cau_hinh.capture_on_cross {
                self.canh_bao = None;
            }
            self.danh_dau_cau_hinh_doi();
        }
        if ui.button("Đặt lại").clicked() {
            self.so_vao = 0;
            self.so_ra = 0;
            self.gui_lenh(Command::ResetCount);
            self.ghi_nhat_ky("Đã đặt lại số đếm".to_owned());
        }
    }

    /// Hình trực tiếp cùng các lớp vẽ đè lên nó, và việc bấm chuột để vẽ vạch.
    fn ve_hinh(&mut self, ui: &mut egui::Ui) {
        // Tay cầm texture chỉ là một con trỏ đếm tham chiếu nên chép rất rẻ;
        // chép ra để phần dưới còn được sửa `self`.
        let Some(texture) = self.texture.clone() else {
            ui.centered_and_justified(|ui| {
                ui.label("Chọn nguồn rồi bấm \"Kết nối\" để xem hình");
            });
            return;
        };

        // Tự tính khung vẽ để lớp phủ nằm trùng khít lên hình.
        let khung = khung_vua_khit(texture.size_vec2(), ui.available_rect_before_wrap());
        let phan_hoi = ui.allocate_rect(khung, egui::Sense::click());
        egui::Image::new(&texture).paint_at(ui, khung);
        if let Some(lop_phu) = &self.lop_phu {
            egui::Image::new(lop_phu).paint_at(ui, khung);
        }
        for cum in &self.cac_cum {
            ui.painter().rect_stroke(
                khung_cua_cum(cum, khung),
                0.0,
                egui::Stroke::new(2.0_f32, MAU_KHUNG_CUM),
                egui::StrokeKind::Inside,
            );
        }
        // Chỉ ghi số cho vật vừa thấy ở hình mới nhất; vật tạm mất dấu thì không vẽ.
        for vat in self.cac_vat.iter().filter(|vat| vat.missed == 0) {
            let tam = diem_man_hinh((vat.cx, vat.cy), khung);
            ui.painter().circle_filled(tam, 4.0_f32, MAU_KHUNG_CUM);
            ve_chu_co_bong(
                ui,
                tam + egui::vec2(8.0, 0.0),
                format!("#{}", vat.id),
                MAU_KHUNG_CUM,
                20.0,
            );
        }

        if self.ket_qua_ai_con_moi() {
            for vat in &self.vat_ai {
                let Some(o) = khung_cua_vat(vat, self.co_hinh_ai, khung) else {
                    continue;
                };
                // Loại đang đếm vẽ đậm; các loại khác vẽ mờ để biết mô hình còn thấy gì.
                let (mau, net, co_chu) = if vat.class_id == self.cau_hinh.count_class {
                    (MAU_VAT_DANG_DEM, 3.0_f32, 18.0)
                } else {
                    (MAU_VAT_KHAC, 1.0_f32, 13.0)
                };
                ui.painter().rect_stroke(
                    o,
                    0.0,
                    egui::Stroke::new(net, mau),
                    egui::StrokeKind::Inside,
                );
                ve_chu_co_bong(
                    ui,
                    o.min + egui::vec2(4.0, 10.0),
                    format!("{} {:.0}%", coco::ten(vat.class_id), vat.score * 100.0),
                    mau,
                    co_chu,
                );
            }
        }

        if let Some(vach) = self.vach() {
            ve_vach_dem(ui, vach, khung);
        }
        self.xu_ly_ve_vach(ui, &phan_hoi, khung);
    }

    /// Khi đang vẽ vạch: nhận hai lần bấm chuột trên hình, vẽ đường xem trước.
    fn xu_ly_ve_vach(&mut self, ui: &mut egui::Ui, phan_hoi: &egui::Response, khung: egui::Rect) {
        if self.ve_vach == VeVach::Khong {
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ve_vach = VeVach::Khong;
            return;
        }
        if phan_hoi.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        // Đã có điểm đầu: kéo một đường xem trước tới chỗ con trỏ.
        if let VeVach::ChoDiemCuoi(dau) = self.ve_vach {
            let dau = diem_man_hinh(dau, khung);
            ui.painter().circle_filled(dau, 5.0_f32, MAU_VACH);
            if let Some(con_tro) = phan_hoi.hover_pos() {
                ui.painter()
                    .line_segment([dau, con_tro], egui::Stroke::new(2.0_f32, MAU_VACH));
            }
        }

        if !phan_hoi.clicked() {
            return;
        }
        let Some(diem) = phan_hoi
            .interact_pointer_pos()
            .and_then(|vi_tri| diem_chuan_hoa(vi_tri, khung))
        else {
            return;
        };

        match self.ve_vach {
            VeVach::Khong => {}
            VeVach::ChoDiemDau => self.ve_vach = VeVach::ChoDiemCuoi(diem),
            VeVach::ChoDiemCuoi(dau) => {
                let vach = Line { a: dau, b: diem };
                if vach.length() < VACH_NGAN_NHAT {
                    self.ve_vach = VeVach::ChoDiemDau;
                    self.ghi_nhat_ky("Vạch quá ngắn, hãy bấm lại hai điểm xa nhau hơn".to_owned());
                } else {
                    self.ve_vach = VeVach::Khong;
                    self.dat_vach(Some(vach));
                    self.ghi_nhat_ky("Đã vẽ vạch đếm, số đếm về 0".to_owned());
                }
            }
        }
    }

    fn ve_thanh_duoi(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("thanh_duoi").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("📷 Chụp ảnh").clicked() {
                    if self.dang_co_hinh() {
                        self.gui_lenh(Command::CaptureNow);
                    } else {
                        self.ghi_nhat_ky("Chưa có hình để chụp".to_owned());
                    }
                }
                if ui.button("📂 Mở thư mục ảnh").clicked() {
                    let _ = std::fs::create_dir_all(&self.cau_hinh.capture_dir);
                    let _ = std::process::Command::new("explorer")
                        .arg(Path::new(&self.cau_hinh.capture_dir))
                        .spawn();
                }
            });

            egui::ScrollArea::vertical()
                .max_height(110.0)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for dong in &self.nhat_ky {
                        ui.label(dong);
                    }
                });
        });
    }
}

impl eframe::App for CamCountApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.nhan_du_lieu(ctx);
        self.luu_cau_hinh_neu_can(ctx);

        self.ve_thanh_tren(ctx);
        self.ve_cai_dat(ctx);
        self.ve_thanh_duoi(ctx);

        egui::CentralPanel::default().show(ctx, |ui| self.ve_hinh(ui));
    }

    /// Ghi cài đặt còn dang dở khi đóng cửa sổ.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.cau_hinh_doi_luc.is_some() {
            let _ = self.cau_hinh.save(Path::new(TEP_CAU_HINH));
        }
    }
}

/// Nạp mô hình AI ở một luồng riêng, vì việc này mất một lúc và cửa sổ không nên đứng chờ.
fn nap_mo_hinh(ctx: &egui::Context) -> TrangThaiAi {
    let Some(tep) = source::tim_tep_kem_theo(detect::TEN_MO_HINH) else {
        return TrangThaiAi::Tat(format!("Không tìm thấy {}", detect::TEN_MO_HINH));
    };

    let (gui, nhan) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let ket_qua = ObjectCounter::load(&tep)
            .map_err(|loi| format!("Không nạp được {}: {loi}", detect::TEN_MO_HINH));
        let _ = gui.send(ket_qua);
        ctx.request_repaint();
    });
    TrangThaiAi::DangNap(nhan)
}

/// Khung lớn nhất nằm giữa `vung`, giữ đúng tỉ lệ rộng/cao của hình.
fn khung_vua_khit(co_hinh: egui::Vec2, vung: egui::Rect) -> egui::Rect {
    if co_hinh.x <= 0.0 || co_hinh.y <= 0.0 {
        return vung;
    }
    let ti_le = (vung.width() / co_hinh.x).min(vung.height() / co_hinh.y);
    egui::Rect::from_center_size(vung.center(), co_hinh * ti_le)
}

/// Đổi một điểm toạ độ 0–1 sang toạ độ màn hình trong `khung` của hình.
fn diem_man_hinh(diem: (f32, f32), khung: egui::Rect) -> egui::Pos2 {
    khung.min + egui::vec2(diem.0 * khung.width(), diem.1 * khung.height())
}

/// Ngược lại: vị trí trên màn hình sang toạ độ 0–1. `None` nếu nằm ngoài hình.
fn diem_chuan_hoa(vi_tri: egui::Pos2, khung: egui::Rect) -> Option<(f32, f32)> {
    if khung.width() <= 0.0 || khung.height() <= 0.0 || !khung.contains(vi_tri) {
        return None;
    }
    Some((
        (vi_tri.x - khung.min.x) / khung.width(),
        (vi_tri.y - khung.min.y) / khung.height(),
    ))
}

/// Đổi khung bao của cụm (toạ độ 0–1) sang toạ độ màn hình trong `khung` của hình.
fn khung_cua_cum(cum: &Blob, khung: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        diem_man_hinh((cum.x1, cum.y1), khung),
        diem_man_hinh((cum.x2, cum.y2), khung),
    )
}

/// Đổi khung của vật (điểm ảnh trên hình cỡ `co_hinh`) sang toạ độ màn hình,
/// cắt gọn trong `khung`. `None` nếu không còn phần nào nằm trong hình.
fn khung_cua_vat(vat: &Detection, co_hinh: (u32, u32), khung: egui::Rect) -> Option<egui::Rect> {
    if co_hinh.0 == 0 || co_hinh.1 == 0 {
        return None;
    }
    let (rong, cao) = (co_hinh.0 as f32, co_hinh.1 as f32);
    let o = egui::Rect::from_min_max(
        diem_man_hinh((vat.x1 / rong, vat.y1 / cao), khung),
        diem_man_hinh((vat.x2 / rong, vat.y2 / cao), khung),
    )
    .intersect(khung);
    (o.width() > 0.0 && o.height() > 0.0).then_some(o)
}

/// Chữ màu kèm bóng đen lệch 1 điểm, để đọc được trên cả nền sáng lẫn nền tối.
fn ve_chu_co_bong(ui: &egui::Ui, vi_tri: egui::Pos2, chu: String, mau: egui::Color32, co_chu: f32) {
    for (lech, mau) in [(1.0_f32, egui::Color32::BLACK), (0.0_f32, mau)] {
        ui.painter().text(
            vi_tri + egui::vec2(lech, lech),
            egui::Align2::LEFT_CENTER,
            &chu,
            egui::FontId::proportional(co_chu),
            mau,
        );
    }
}

/// Vẽ vạch đếm, hai đầu mút, và mũi tên chỉ chiều "Vào" ở giữa vạch.
fn ve_vach_dem(ui: &egui::Ui, vach: Line, khung: egui::Rect) {
    let (a, b) = (diem_man_hinh(vach.a, khung), diem_man_hinh(vach.b, khung));
    ui.painter()
        .line_segment([a, b], egui::Stroke::new(3.0_f32, MAU_VACH));
    ui.painter().circle_filled(a, 5.0_f32, MAU_VACH);
    ui.painter().circle_filled(b, 5.0_f32, MAU_VACH);

    let (goc, ngon) = mui_ten_vao(vach);
    let (goc, ngon) = (diem_man_hinh(goc, khung), diem_man_hinh(ngon, khung));
    ui.painter()
        .arrow(goc, ngon - goc, egui::Stroke::new(3.0_f32, MAU_VACH));
    ve_chu_co_bong(
        ui,
        ngon + egui::vec2(6.0, 0.0),
        "Vào".to_owned(),
        MAU_VACH,
        20.0,
    );
}

/// Gốc và ngọn (toạ độ 0–1) của mũi tên chỉ chiều "Vào": từ giữa vạch sang bên dương.
fn mui_ten_vao(vach: Line) -> ((f32, f32), (f32, f32)) {
    let giua = ((vach.a.0 + vach.b.0) / 2.0, (vach.a.1 + vach.b.1) / 2.0);
    let (nx, ny) = vach.in_direction();
    (giua, (giua.0 + nx * DAI_MUI_TEN, giua.1 + ny * DAI_MUI_TEN))
}

/// Ảnh `MASK_W × MASK_H`: ô `true` tô màu vùng chuyển động, ô `false` trong suốt.
fn anh_tu_mat_na(mat_na: &[bool]) -> egui::ColorImage {
    let mut rgba = vec![0u8; mat_na.len() * 4];
    for (diem, o) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(mat_na) {
        if *o {
            *diem = MAU_VUNG_CHUYEN_DONG;
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([MASK_W, MASK_H], &rgba)
}

fn ten_file(duong_dan: &Path) -> String {
    duong_dan
        .file_name()
        .map(|ten| ten.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Đổi số byte thành chữ dễ đọc: "18.2 MB", "5.0 GB".
fn doc_dung_luong(so_byte: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    let so_byte = so_byte as f64;
    if so_byte >= GB {
        format!("{:.1} GB", so_byte / GB)
    } else {
        format!("{:.1} MB", so_byte / MB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khung_giu_ti_le_va_nam_giua() {
        let vung = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(800.0, 300.0));
        // Hình 4:3 trong vùng rộng: cao hết cỡ, hai bên chừa trống.
        let khung = khung_vua_khit(egui::vec2(640.0, 480.0), vung);
        assert_eq!(khung.size(), egui::vec2(400.0, 300.0));
        assert_eq!(khung.center(), vung.center());

        // Vùng hẹp: rộng hết cỡ.
        let vung = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, 900.0));
        assert_eq!(
            khung_vua_khit(egui::vec2(640.0, 480.0), vung).size(),
            egui::vec2(320.0, 240.0)
        );
    }

    #[test]
    fn khung_cum_theo_khung_hinh() {
        let khung = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 300.0));
        let cum = Blob {
            x1: 0.25,
            y1: 0.5,
            x2: 0.75,
            y2: 1.0,
            cx: 0.5,
            cy: 0.75,
            area: 1,
        };
        let o = khung_cua_cum(&cum, khung);
        assert_eq!(o.min, egui::pos2(200.0, 200.0));
        assert_eq!(o.max, egui::pos2(400.0, 350.0));
    }

    #[test]
    fn doi_toa_do_man_hinh_va_chuan_hoa() {
        let khung = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 300.0));

        assert_eq!(diem_man_hinh((0.25, 0.5), khung), egui::pos2(200.0, 200.0));
        assert_eq!(
            diem_chuan_hoa(egui::pos2(200.0, 200.0), khung),
            Some((0.25, 0.5))
        );
        // Góc của hình vẫn tính là trong hình.
        assert_eq!(diem_chuan_hoa(khung.min, khung), Some((0.0, 0.0)));
        assert_eq!(diem_chuan_hoa(khung.max, khung), Some((1.0, 1.0)));

        // Bấm ra ngoài hình (phần chừa trống quanh hình) thì không tính.
        assert_eq!(diem_chuan_hoa(egui::pos2(99.0, 200.0), khung), None);
        assert_eq!(diem_chuan_hoa(egui::pos2(200.0, 351.0), khung), None);
        // Khung chưa có kích thước thì không chia cho 0.
        let rong = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(0.0, 0.0));
        assert_eq!(diem_chuan_hoa(egui::pos2(0.0, 0.0), rong), None);
    }

    fn vat(x1: f32, y1: f32, x2: f32, y2: f32, class_id: usize) -> Detection {
        Detection {
            x1,
            y1,
            x2,
            y2,
            score: 0.9,
            class_id,
        }
    }

    #[test]
    fn khung_vat_theo_khung_hinh() {
        // Hình 640×480 vẽ nhỏ lại một nửa, đặt lệch (100, 50) trên màn hình.
        let khung = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(320.0, 240.0));
        let o = khung_cua_vat(&vat(160.0, 120.0, 480.0, 360.0, 0), (640, 480), khung).unwrap();
        assert_eq!(o.min, egui::pos2(180.0, 110.0));
        assert_eq!(o.max, egui::pos2(340.0, 230.0));

        // Khung thò ra ngoài hình bị cắt gọn lại.
        let o = khung_cua_vat(&vat(-50.0, -50.0, 700.0, 240.0, 0), (640, 480), khung).unwrap();
        assert_eq!(o.min, khung.min);
        assert_eq!(o.max, egui::pos2(420.0, 170.0));

        // Nằm hẳn ngoài hình, hoặc chưa biết cỡ hình: không vẽ.
        assert!(khung_cua_vat(&vat(700.0, 0.0, 800.0, 100.0, 0), (640, 480), khung).is_none());
        assert!(khung_cua_vat(&vat(0.0, 0.0, 10.0, 10.0, 0), (0, 0), khung).is_none());
    }

    #[test]
    fn mui_ten_chi_ve_ben_vao() {
        let vach = Line {
            a: (0.5, 0.2),
            b: (0.5, 0.8),
        };
        let (goc, ngon) = mui_ten_vao(vach);
        assert_eq!(goc, (0.5, 0.5));
        // Ngọn mũi tên nằm bên dương, là bên mà vật đi tới thì được tính "Vào".
        assert!((vach.signed_distance(ngon) - DAI_MUI_TEN).abs() < 1e-6);
        // Đổi chiều vạch thì mũi tên quay sang bên kia.
        let (_, ngon_nguoc) = mui_ten_vao(vach.reversed());
        assert!(vach.signed_distance(ngon_nguoc) < 0.0);
    }

    #[test]
    fn anh_mat_na_do_o_bat_trong_suot_o_tat() {
        let mut mat_na = vec![false; MASK_W * MASK_H];
        mat_na[1] = true;
        let anh = anh_tu_mat_na(&mat_na);
        assert_eq!(anh.size, [MASK_W, MASK_H]);
        assert_eq!(anh.pixels[0], egui::Color32::TRANSPARENT);
        assert_eq!(anh.pixels[1].a(), MAU_VUNG_CHUYEN_DONG[3]);
        assert!(anh.pixels[1].r() > 0 && anh.pixels[1].g() == 0);
    }

    #[test]
    fn doc_dung_luong_mb_va_gb() {
        assert_eq!(doc_dung_luong(0), "0.0 MB");
        assert_eq!(doc_dung_luong(18 * 1024 * 1024), "18.0 MB");
        assert_eq!(doc_dung_luong(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
