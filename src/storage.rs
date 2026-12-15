use crate::frame::Frame;
use chrono::NaiveDateTime;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub enum CaptureKind {
    Motion,
    Manual,
}

impl CaptureKind {
    /// Tên ngắn dùng trong tên file và trong nhật ký.
    pub fn ten(self) -> &'static str {
        match self {
            CaptureKind::Motion => "motion",
            CaptureKind::Manual => "manual",
        }
    }
}

pub fn capture_path(root: &Path, now: NaiveDateTime, kind: CaptureKind) -> PathBuf {
    let thu_muc_ngay = now.format("%Y-%m-%d").to_string();
    let ten_file = format!("{}_{}.jpg", now.format("%H%M%S_%3f"), kind.ten());

    root.join(thu_muc_ngay).join(ten_file)
}

pub fn save_jpeg(frame: &Frame, path: &Path) -> anyhow::Result<()> {
    if let Some(thu_muc) = path.parent() {
        std::fs::create_dir_all(thu_muc)?;
    }
    image::save_buffer(
        path,
        &frame.rgb,
        frame.width,
        frame.height,
        image::ColorType::Rgb8,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn luc(
        nam: i32,
        thang: u32,
        ngay: u32,
        gio: u32,
        phut: u32,
        giay: u32,
        ms: u32,
    ) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(nam, thang, ngay)
            .unwrap()
            .and_hms_milli_opt(gio, phut, giay, ms)
            .unwrap()
    }

    #[test]
    fn ten_file_manual() {
        let duong_dan = capture_path(
            Path::new("captures"),
            luc(2026, 12, 15, 14, 3, 5, 412),
            CaptureKind::Manual,
        );
        assert_eq!(
            duong_dan,
            PathBuf::from("captures/2026-12-15/140305_412_manual.jpg")
        );
    }

    #[test]
    fn ten_file_motion() {
        let duong_dan = capture_path(
            Path::new("captures"),
            luc(2026, 12, 15, 14, 2, 11, 87),
            CaptureKind::Motion,
        );
        assert_eq!(
            duong_dan,
            PathBuf::from("captures/2026-12-15/140211_087_motion.jpg")
        );
    }

    #[test]
    fn qua_nua_dem() {
        let duong_dan = capture_path(
            Path::new("captures"),
            luc(2026, 12, 16, 0, 0, 0, 1),
            CaptureKind::Manual,
        );
        assert_eq!(
            duong_dan,
            PathBuf::from("captures/2026-12-16/000000_001_manual.jpg")
        );
    }
}
