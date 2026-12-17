use crate::frame::Frame;
use chrono::{NaiveDate, NaiveDateTime};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CaptureKind {
    Motion,
    Manual,
    /// Chụp vì có vật vừa đi qua vạch đếm.
    Cross,
    /// Chụp vì số vật AI đếm được vừa thay đổi.
    Count,
}

impl CaptureKind {
    /// Tên ngắn dùng trong tên file và trong nhật ký.
    pub fn ten(self) -> &'static str {
        match self {
            CaptureKind::Motion => "motion",
            CaptureKind::Manual => "manual",
            CaptureKind::Cross => "cross",
            CaptureKind::Count => "count",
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

/// Ảnh mới hơn mức này không bao giờ bị xoá tự động.
const TUOI_TOI_THIEU_DE_XOA: Duration = Duration::from_secs(3600);

/// Kết quả của việc giữ thư mục ảnh dưới giới hạn dung lượng.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LimitOutcome {
    /// Đang dưới giới hạn, không phải làm gì.
    Ok,
    /// Đã xoá bấy nhiêu ảnh cũ và giờ đã dưới giới hạn.
    Deleted(usize),
    /// Vẫn vượt giới hạn vì phần còn lại đều là ảnh mới (dưới 1 giờ).
    StillOver { deleted: usize },
}

/// Dung lượng đang dùng của thư mục ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Usage {
    pub bytes: u64,
    pub today: usize,
}

struct TepAnh {
    duong_dan: PathBuf,
    sua_luc: SystemTime,
    kich_thuoc: u64,
}

/// Liệt kê mọi file nằm trong các thư mục ngày của `root`.
fn liet_ke(root: &Path) -> io::Result<Vec<TepAnh>> {
    let cac_ngay = match std::fs::read_dir(root) {
        Ok(cac_ngay) => cac_ngay,
        Err(loi) if loi.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(loi) => return Err(loi),
    };

    let mut ket_qua = Vec::new();
    for ngay in cac_ngay {
        let ngay = ngay?;
        if !ngay.file_type()?.is_dir() {
            continue;
        }
        for tep in std::fs::read_dir(ngay.path())? {
            let tep = tep?;
            let thong_tin = tep.metadata()?;
            if thong_tin.is_file() {
                ket_qua.push(TepAnh {
                    duong_dan: tep.path(),
                    sua_luc: thong_tin.modified()?,
                    kich_thuoc: thong_tin.len(),
                });
            }
        }
    }
    Ok(ket_qua)
}

/// Xoá từng ảnh cũ nhất cho tới khi thư mục dưới `max_bytes`.
/// Không xoá ảnh mới hơn 1 giờ so với `now`.
pub fn enforce_limit(root: &Path, max_bytes: u64, now: SystemTime) -> io::Result<LimitOutcome> {
    let mut cac_tep = liet_ke(root)?;
    let mut tong: u64 = cac_tep.iter().map(|tep| tep.kich_thuoc).sum();
    if tong <= max_bytes {
        return Ok(LimitOutcome::Ok);
    }

    cac_tep.sort_by_key(|tep| tep.sua_luc);

    let mut da_xoa = 0;
    for tep in &cac_tep {
        if tong <= max_bytes {
            break;
        }
        let tuoi = now.duration_since(tep.sua_luc).unwrap_or(Duration::ZERO);
        if tuoi < TUOI_TOI_THIEU_DE_XOA {
            break; // Đã sắp xếp theo tuổi, nên các file sau còn mới hơn.
        }
        std::fs::remove_file(&tep.duong_dan)?;
        tong -= tep.kich_thuoc;
        da_xoa += 1;

        // Dọn thư mục ngày nếu đã trống. Thư mục còn file thì lệnh này tự thất bại, bỏ qua.
        if let Some(thu_muc_ngay) = tep.duong_dan.parent() {
            let _ = std::fs::remove_dir(thu_muc_ngay);
        }
    }

    if tong > max_bytes {
        Ok(LimitOutcome::StillOver { deleted: da_xoa })
    } else {
        Ok(LimitOutcome::Deleted(da_xoa))
    }
}

/// Tổng dung lượng thư mục ảnh và số ảnh của ngày `today`.
pub fn usage(root: &Path, today: NaiveDate) -> io::Result<Usage> {
    let ten_hom_nay = today.format("%Y-%m-%d").to_string();
    let mut ket_qua = Usage::default();

    for tep in liet_ke(root)? {
        ket_qua.bytes += tep.kich_thuoc;
        let thuoc_hom_nay = tep
            .duong_dan
            .parent()
            .and_then(|thu_muc| thu_muc.file_name())
            .is_some_and(|ten| ten.to_string_lossy() == ten_hom_nay);
        if thuoc_hom_nay {
            ket_qua.today += 1;
        }
    }
    Ok(ket_qua)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn ten_file_cross() {
        let luc = NaiveDate::from_ymd_opt(2026, 12, 15)
            .unwrap()
            .and_hms_milli_opt(14, 3, 5, 412)
            .unwrap();
        assert_eq!(
            capture_path(Path::new("captures"), luc, CaptureKind::Cross),
            PathBuf::from("captures/2026-12-15/140305_412_cross.jpg")
        );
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

    const PHUT: u64 = 60;
    const GIO: u64 = 3600;

    /// Tạo một file `so_byte` byte, có thời gian sửa lùi về trước `tuoi_giay` giây.
    fn tao_tep(
        root: &Path,
        ngay: &str,
        ten: &str,
        so_byte: usize,
        bay_gio: SystemTime,
        tuoi_giay: u64,
    ) -> PathBuf {
        let thu_muc = root.join(ngay);
        std::fs::create_dir_all(&thu_muc).unwrap();
        let duong_dan = thu_muc.join(ten);
        std::fs::write(&duong_dan, vec![0u8; so_byte]).unwrap();
        let tep = std::fs::File::options()
            .write(true)
            .open(&duong_dan)
            .unwrap();
        tep.set_modified(bay_gio - Duration::from_secs(tuoi_giay))
            .unwrap();
        duong_dan
    }

    #[test]
    fn thu_muc_chua_co() {
        let tam = tempfile::tempdir().unwrap();
        let root = tam.path().join("chua_tao");
        assert_eq!(
            enforce_limit(&root, 100, SystemTime::now()).unwrap(),
            LimitOutcome::Ok
        );
    }

    #[test]
    fn duoi_gioi_han() {
        let tam = tempfile::tempdir().unwrap();
        let bay_gio = SystemTime::now();
        let a = tao_tep(tam.path(), "2026-12-14", "a.jpg", 100, bay_gio, 3 * GIO);

        assert_eq!(
            enforce_limit(tam.path(), 100, bay_gio).unwrap(),
            LimitOutcome::Ok
        );
        assert!(a.exists());
    }

    #[test]
    fn xoa_file_cu_nhat() {
        let tam = tempfile::tempdir().unwrap();
        let bay_gio = SystemTime::now();
        let cu_nhat = tao_tep(tam.path(), "2026-12-14", "a.jpg", 100, bay_gio, 3 * GIO);
        let cu = tao_tep(tam.path(), "2026-12-15", "b.jpg", 100, bay_gio, 2 * GIO);
        let moi = tao_tep(tam.path(), "2026-12-15", "c.jpg", 100, bay_gio, 10 * PHUT);

        assert_eq!(
            enforce_limit(tam.path(), 250, bay_gio).unwrap(),
            LimitOutcome::Deleted(1)
        );
        assert!(!cu_nhat.exists());
        assert!(cu.exists());
        assert!(moi.exists());
        // Thư mục ngày 14 đã trống nên được dọn luôn.
        assert!(!tam.path().join("2026-12-14").exists());
    }

    #[test]
    fn xoa_nhieu_file_cho_du() {
        let tam = tempfile::tempdir().unwrap();
        let bay_gio = SystemTime::now();
        tao_tep(tam.path(), "2026-12-15", "a.jpg", 100, bay_gio, 3 * GIO);
        tao_tep(tam.path(), "2026-12-15", "b.jpg", 100, bay_gio, 2 * GIO);
        let moi = tao_tep(tam.path(), "2026-12-15", "c.jpg", 100, bay_gio, 10 * PHUT);

        assert_eq!(
            enforce_limit(tam.path(), 150, bay_gio).unwrap(),
            LimitOutcome::Deleted(2)
        );
        assert!(moi.exists());
    }

    #[test]
    fn chi_con_file_moi() {
        let tam = tempfile::tempdir().unwrap();
        let bay_gio = SystemTime::now();
        let a = tao_tep(tam.path(), "2026-12-15", "a.jpg", 100, bay_gio, 30 * PHUT);
        let b = tao_tep(tam.path(), "2026-12-15", "b.jpg", 100, bay_gio, 20 * PHUT);
        let c = tao_tep(tam.path(), "2026-12-15", "c.jpg", 100, bay_gio, 10 * PHUT);

        assert_eq!(
            enforce_limit(tam.path(), 250, bay_gio).unwrap(),
            LimitOutcome::StillOver { deleted: 0 }
        );
        assert!(a.exists() && b.exists() && c.exists());
    }

    #[test]
    fn xoa_file_cu_nhung_van_vuot() {
        let tam = tempfile::tempdir().unwrap();
        let bay_gio = SystemTime::now();
        let cu = tao_tep(tam.path(), "2026-12-15", "a.jpg", 100, bay_gio, 3 * GIO);
        let b = tao_tep(tam.path(), "2026-12-15", "b.jpg", 100, bay_gio, 20 * PHUT);
        let c = tao_tep(tam.path(), "2026-12-15", "c.jpg", 100, bay_gio, 10 * PHUT);

        assert_eq!(
            enforce_limit(tam.path(), 150, bay_gio).unwrap(),
            LimitOutcome::StillOver { deleted: 1 }
        );
        assert!(!cu.exists());
        assert!(b.exists() && c.exists());
    }

    #[test]
    fn dem_dung_luong_va_anh_hom_nay() {
        let tam = tempfile::tempdir().unwrap();
        let bay_gio = SystemTime::now();
        tao_tep(tam.path(), "2026-12-14", "a.jpg", 100, bay_gio, 0);
        tao_tep(tam.path(), "2026-12-15", "b.jpg", 200, bay_gio, 0);
        tao_tep(tam.path(), "2026-12-15", "c.jpg", 300, bay_gio, 0);

        let hom_nay = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        assert_eq!(
            usage(tam.path(), hom_nay).unwrap(),
            Usage {
                bytes: 600,
                today: 2
            }
        );
    }

    #[test]
    fn dung_luong_thu_muc_chua_co() {
        let tam = tempfile::tempdir().unwrap();
        let hom_nay = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        assert_eq!(
            usage(&tam.path().join("khong_co"), hom_nay).unwrap(),
            Usage::default()
        );
    }
}
