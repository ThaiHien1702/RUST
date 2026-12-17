use crate::eventlog;
use crate::frame::Frame;
use crate::storage::{self, CaptureKind, LimitOutcome, Usage};
use std::path::PathBuf;
use std::time::SystemTime;

/// Nơi lưu ảnh và nhật ký, cùng giới hạn dung lượng.
#[derive(Debug, Clone)]
pub struct NoiLuu {
    pub thu_muc_anh: PathBuf,
    pub tep_su_kien: PathBuf,
    /// File CSV ghi từng lần có vật qua vạch.
    pub tep_qua_vach: PathBuf,
    /// File CSV ghi số vật AI đếm được theo thời gian.
    pub tep_so_dem: PathBuf,
    pub gioi_han_byte: u64,
}

/// Kết quả của một lần chụp thành công.
#[derive(Debug)]
pub struct DaChup {
    pub duong_dan: PathBuf,
    pub gioi_han: LimitOutcome,
    pub dung_luong: Usage,
}

/// Lưu hình thành file JPEG theo giờ hiện tại, ghi nhật ký, rồi dọn ảnh cũ nếu vượt giới hạn.
pub fn chup(frame: &Frame, kind: CaptureKind, noi_luu: &NoiLuu) -> anyhow::Result<DaChup> {
    let bay_gio = chrono::Local::now().naive_local();
    let duong_dan = storage::capture_path(&noi_luu.thu_muc_anh, bay_gio, kind);

    storage::save_jpeg(frame, &duong_dan)?;

    let ten_file = duong_dan
        .file_name()
        .map(|ten| ten.to_string_lossy().into_owned())
        .unwrap_or_default();
    eventlog::append_event(&noi_luu.tep_su_kien, bay_gio, kind.ten(), &ten_file)?;

    let gioi_han = storage::enforce_limit(
        &noi_luu.thu_muc_anh,
        noi_luu.gioi_han_byte,
        SystemTime::now(),
    )?;
    let dung_luong = storage::usage(&noi_luu.thu_muc_anh, bay_gio.date())?;

    Ok(DaChup {
        duong_dan,
        gioi_han,
        dung_luong,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chup_tao_anh_va_ghi_nhat_ky() {
        let tam = tempfile::tempdir().unwrap();
        let noi_luu = NoiLuu {
            thu_muc_anh: tam.path().join("captures"),
            tep_su_kien: tam.path().join("events.csv"),
            tep_qua_vach: tam.path().join("crossings.csv"),
            tep_so_dem: tam.path().join("counts.csv"),
            gioi_han_byte: 10_000_000,
        };
        let hinh = Frame::from_raw(4, 4, vec![128; 48]).unwrap();

        let da_chup = chup(&hinh, CaptureKind::Manual, &noi_luu).unwrap();

        assert!(da_chup.duong_dan.exists());
        assert_eq!(da_chup.gioi_han, LimitOutcome::Ok);
        assert_eq!(da_chup.dung_luong.today, 1);
        let nhat_ky = std::fs::read_to_string(&noi_luu.tep_su_kien).unwrap();
        assert_eq!(nhat_ky.lines().count(), 2);
        assert!(nhat_ky.lines().nth(1).unwrap().contains(",manual,"));
    }

    #[test]
    fn vuot_gioi_han_ma_chi_co_anh_moi() {
        let tam = tempfile::tempdir().unwrap();
        let noi_luu = NoiLuu {
            thu_muc_anh: tam.path().join("captures"),
            tep_su_kien: tam.path().join("events.csv"),
            tep_qua_vach: tam.path().join("crossings.csv"),
            tep_so_dem: tam.path().join("counts.csv"),
            gioi_han_byte: 10, // nhỏ hơn bất kỳ file JPEG nào
        };
        let hinh = Frame::from_raw(4, 4, vec![128; 48]).unwrap();

        let da_chup = chup(&hinh, CaptureKind::Motion, &noi_luu).unwrap();

        // Ảnh vừa chụp không bị xoá dù đã vượt giới hạn.
        assert_eq!(da_chup.gioi_han, LimitOutcome::StillOver { deleted: 0 });
        assert!(da_chup.duong_dan.exists());
    }
}
