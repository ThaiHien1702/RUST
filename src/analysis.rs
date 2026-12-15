use crate::capture;
use crate::cooldown::Cooldown;
use crate::frame::Frame;
use crate::motion::MotionDetector;
use crate::storage::CaptureKind;
use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// Lệnh từ giao diện gửi xuống luồng phân tích.
pub enum Command {
    SetSensitivity(f32),
    SetAutoCapture(bool),
    SetCooldown(Duration),
}

/// Kết quả luồng phân tích gửi về giao diện.
pub enum Event {
    Motion { moving: bool, ratio: f32 },
    Captured(Result<PathBuf, String>),
}

/// Tạo luồng phân tích: nhận hình, phát hiện chuyển động, tự chụp khi cần.
pub fn spawn(
    frames: Receiver<Arc<Frame>>,
    commands: Receiver<Command>,
    events: Sender<Event>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let mut may_do = MotionDetector::new(0.02);
        let mut nghi = Cooldown::new(Duration::from_secs(5));
        let mut tu_chup = false;

        // Vòng lặp kết thúc khi luồng đọc hình dừng (đầu gửi bị hủy).
        while let Ok(hinh) = frames.recv() {
            // Nhận hết các lệnh đang chờ trước khi xử lý hình.
            while let Ok(lenh) = commands.try_recv() {
                match lenh {
                    Command::SetSensitivity(gia_tri) => may_do.set_sensitivity(gia_tri),
                    Command::SetAutoCapture(bat) => tu_chup = bat,
                    Command::SetCooldown(khoang) => nghi.set_period(khoang),
                }
            }

            let moving = may_do.update(&hinh);
            let ket_qua = Event::Motion {
                moving,
                ratio: may_do.ratio(),
            };
            if events.send(ket_qua).is_err() {
                break; // Giao diện đã đóng.
            }

            if moving && tu_chup && nghi.ready(Instant::now()) {
                let da_luu =
                    capture::chup(&hinh, CaptureKind::Motion).map_err(|loi| loi.to_string());
                if events.send(Event::Captured(da_luu)).is_err() {
                    break;
                }
            }

            ctx.request_repaint();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, sync_channel};

    fn hinh(co_khoi_trang: bool) -> Arc<Frame> {
        let (rong, cao) = (640u32, 360u32);
        let mut rgb = vec![128u8; (rong * cao * 3) as usize];
        if co_khoi_trang {
            for y in 0..180 {
                for x in 0..320 {
                    let i = ((y * rong + x) * 3) as usize;
                    rgb[i..i + 3].fill(255);
                }
            }
        }
        Arc::new(Frame::from_raw(rong, cao, rgb).unwrap())
    }

    #[test]
    fn luong_phan_tich_bao_chuyen_dong() {
        let (gui_hinh, nhan_hinh) = sync_channel(16);
        let (_gui_lenh, nhan_lenh) = channel();
        let (gui_su_kien, nhan_su_kien) = channel();
        spawn(nhan_hinh, nhan_lenh, gui_su_kien, egui::Context::default());

        // 5 hình yên rồi 3 hình có khối trắng; tự chụp đang tắt nên không ghi gì ra đĩa.
        for _ in 0..5 {
            gui_hinh.send(hinh(false)).unwrap();
        }
        for _ in 0..3 {
            gui_hinh.send(hinh(true)).unwrap();
        }
        drop(gui_hinh); // Hết hình → luồng phân tích tự dừng.

        let ket_qua: Vec<bool> = nhan_su_kien
            .iter()
            .map(|su_kien| match su_kien {
                Event::Motion { moving, .. } => moving,
                Event::Captured(_) => panic!("không được chụp khi tự chụp đang tắt"),
            })
            .collect();

        assert_eq!(
            ket_qua,
            [false, false, false, false, false, false, false, true]
        );
    }
}
