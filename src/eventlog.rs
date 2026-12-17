use chrono::NaiveDateTime;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

/// Ghi thêm một dòng vào file nhật ký CSV. Tạo file kèm dòng tiêu đề nếu chưa có.
pub fn append_event(path: &Path, time: NaiveDateTime, kind: &str, file: &str) -> io::Result<()> {
    let da_co = path.exists();
    let mut tep = OpenOptions::new().create(true).append(true).open(path)?;

    if !da_co {
        writeln!(tep, "thoi_gian,su_kien,file")?;
    }
    writeln!(
        tep,
        "{},{},{}",
        time.format("%Y-%m-%d %H:%M:%S"),
        kind,
        file
    )
}

/// Ghi thêm một lần qua vạch vào file CSV, kèm tổng số tính tới lúc đó.
/// Tạo file kèm dòng tiêu đề nếu chưa có.
pub fn append_crossing(
    path: &Path,
    time: NaiveDateTime,
    dir: &str,
    in_total: u64,
    out_total: u64,
) -> io::Result<()> {
    let da_co = path.exists();
    let mut tep = OpenOptions::new().create(true).append(true).open(path)?;

    if !da_co {
        writeln!(tep, "thoi_gian,chieu,tong_vao,tong_ra")?;
    }
    writeln!(
        tep,
        "{},{},{},{}",
        time.format("%Y-%m-%d %H:%M:%S"),
        dir,
        in_total,
        out_total
    )
}

/// Dấu đầu file (BOM) để Excel hiểu file là UTF-8 và hiện đúng tiếng Việt có dấu.
const BOM: &str = "\u{FEFF}";

/// Ghi thêm một dòng số đếm của AI vào file CSV: lúc nào, loại vật gì, đang có bao nhiêu.
/// Tạo file kèm dòng tiêu đề nếu chưa có.
pub fn append_count(path: &Path, time: NaiveDateTime, class: &str, count: usize) -> io::Result<()> {
    let da_co = path.exists();
    let mut tep = OpenOptions::new().create(true).append(true).open(path)?;

    if !da_co {
        writeln!(tep, "{BOM}thoi_gian,loai,so_luong")?;
    }
    writeln!(
        tep,
        "{},{},{}",
        time.format("%Y-%m-%d %H:%M:%S"),
        class,
        count
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn luc(giay: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 15)
            .unwrap()
            .and_hms_opt(14, 2, giay)
            .unwrap()
    }

    #[test]
    fn tao_file_co_tieu_de() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("events.csv");

        append_event(&tep, luc(11), "motion", "140211_087_motion.jpg").unwrap();

        let noi_dung = std::fs::read_to_string(&tep).unwrap();
        assert_eq!(
            noi_dung,
            "thoi_gian,su_kien,file\n2026-12-15 14:02:11,motion,140211_087_motion.jpg\n"
        );
    }

    #[test]
    fn qua_vach_tao_file_co_tieu_de() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("crossings.csv");

        append_crossing(&tep, luc(11), "vao", 1, 0).unwrap();
        append_crossing(&tep, luc(20), "ra", 1, 1).unwrap();

        let noi_dung = std::fs::read_to_string(&tep).unwrap();
        assert_eq!(
            noi_dung,
            "thoi_gian,chieu,tong_vao,tong_ra\n\
             2026-12-15 14:02:11,vao,1,0\n\
             2026-12-15 14:02:20,ra,1,1\n"
        );
    }

    #[test]
    fn so_dem_tao_file_co_tieu_de() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("counts.csv");

        append_count(&tep, luc(11), "người", 3).unwrap();
        append_count(&tep, luc(20), "người", 2).unwrap();

        let noi_dung = std::fs::read_to_string(&tep).unwrap();
        assert_eq!(
            noi_dung,
            "\u{FEFF}thoi_gian,loai,so_luong\n\
             2026-12-15 14:02:11,người,3\n\
             2026-12-15 14:02:20,người,2\n"
        );
    }

    #[test]
    fn so_dem_khong_ghi_duoc_thi_bao_loi() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("khong_co").join("counts.csv");
        assert!(append_count(&tep, luc(11), "người", 1).is_err());
    }

    #[test]
    fn qua_vach_khong_ghi_duoc_thi_bao_loi() {
        let thu_muc = tempfile::tempdir().unwrap();
        // Đường dẫn trỏ vào một thư mục không tồn tại.
        let tep = thu_muc.path().join("khong_co").join("crossings.csv");
        assert!(append_crossing(&tep, luc(11), "vao", 1, 0).is_err());
    }

    #[test]
    fn ghi_noi_tiep() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("events.csv");

        append_event(&tep, luc(11), "motion", "a.jpg").unwrap();
        append_event(&tep, luc(20), "manual", "b.jpg").unwrap();

        let noi_dung = std::fs::read_to_string(&tep).unwrap();
        assert_eq!(noi_dung.lines().count(), 3);
        assert_eq!(noi_dung.lines().next(), Some("thoi_gian,su_kien,file"));
    }
}
