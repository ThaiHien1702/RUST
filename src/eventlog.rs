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
