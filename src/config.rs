use crate::source::SourceKind;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::Path;

/// Các cài đặt được nhớ giữa những lần mở ứng dụng (file `config.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Nguồn hình: webcam, camera IP hoặc file video.
    #[serde(deserialize_with = "doc_nguon")]
    pub source: SourceKind,
    /// Tỉ lệ khung hình phải thay đổi để tính là chuyển động (0.02 = 2%).
    pub sensitivity: f32,
    /// Số giây nghỉ giữa hai lần tự chụp.
    pub cooldown_secs: u64,
    /// Thư mục lưu ảnh.
    pub capture_dir: String,
    /// Có tự chụp khi có chuyển động không.
    pub auto_capture: bool,
    /// Giới hạn dung lượng thư mục ảnh, tính bằng byte.
    pub max_capture_bytes: u64,
    /// Vạch đếm `[ax, ay, bx, by]`, toạ độ 0–1. Không có = chưa vẽ vạch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<[f32; 4]>,
    /// Có chụp ảnh mỗi khi có vật qua vạch không.
    pub capture_on_cross: bool,
    /// Có chạy mô hình AI để đếm vật không (tốn CPU).
    pub ai_enabled: bool,
    /// Loại vật đang đếm, theo số thứ tự trong 80 loại của COCO (0 = người).
    pub count_class: usize,
    /// Có chụp ảnh mỗi khi số vật AI đếm được thay đổi không.
    pub capture_on_count: bool,
    /// Đếm qua vạch theo vật AI nhìn thấy (true) hay theo cụm chuyển động (false).
    pub line_by_ai: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            source: SourceKind::Webcam("1080P Web Camera".to_owned()),
            sensitivity: 0.02,
            cooldown_secs: 5,
            capture_dir: "captures".to_owned(),
            auto_capture: true,
            max_capture_bytes: 5 * 1024 * 1024 * 1024,
            line: None,
            capture_on_cross: false,
            ai_enabled: true,
            count_class: 0,
            capture_on_count: false,
            line_by_ai: false,
        }
    }
}

/// File cũ ghi `source = "Tên webcam"`; file mới ghi theo loại nguồn. Đọc được cả hai.
fn doc_nguon<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SourceKind, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum HaiKieu {
        TenWebcam(String),
        Nguon(SourceKind),
    }

    Ok(match HaiKieu::deserialize(deserializer)? {
        HaiKieu::TenWebcam(ten) => SourceKind::Webcam(ten),
        HaiKieu::Nguon(nguon) => nguon,
    })
}

impl Config {
    /// Đọc cấu hình. Không bao giờ thất bại: thiếu file thì dùng mặc định, file hỏng thì
    /// dùng mặc định và trả kèm một thông báo để hiện cho người dùng.
    pub fn load(path: &Path) -> (Config, Option<String>) {
        let noi_dung = match std::fs::read_to_string(path) {
            Ok(noi_dung) => noi_dung,
            Err(loi) if loi.kind() == std::io::ErrorKind::NotFound => {
                return (Config::default(), None);
            }
            Err(loi) => {
                let thong_bao = format!(
                    "Không đọc được {}: {loi}. Dùng cài đặt mặc định.",
                    path.display()
                );
                return (Config::default(), Some(thong_bao));
            }
        };

        match toml::from_str::<Config>(&noi_dung) {
            Ok(mut cau_hinh) => {
                cau_hinh.kep_gia_tri();
                (cau_hinh, None)
            }
            Err(_) => {
                let thong_bao = format!("File {} bị hỏng. Dùng cài đặt mặc định.", path.display());
                (Config::default(), Some(thong_bao))
            }
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let noi_dung = toml::to_string_pretty(self)?;
        std::fs::write(path, noi_dung)?;
        Ok(())
    }

    /// Đưa các giá trị về khoảng hợp lệ, phòng khi file bị sửa tay sai.
    fn kep_gia_tri(&mut self) {
        self.sensitivity = self.sensitivity.clamp(0.005, 0.2);
        self.cooldown_secs = self.cooldown_secs.clamp(1, 600);
        self.count_class = self.count_class.min(crate::detect::coco::NAMES.len() - 1);
        // Vạch có số không hợp lệ (NaN, vô cực) thì coi như chưa vẽ.
        self.line = self
            .line
            .filter(|so| so.iter().all(|x| x.is_finite()))
            .map(|so| so.map(|x| x.clamp(0.0, 1.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thieu_file_dung_mac_dinh() {
        let thu_muc = tempfile::tempdir().unwrap();
        let (cau_hinh, thong_bao) = Config::load(&thu_muc.path().join("config.toml"));
        assert_eq!(cau_hinh, Config::default());
        assert!(thong_bao.is_none());
    }

    #[test]
    fn file_hong_dung_mac_dinh() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        std::fs::write(&tep, "day khong phai toml = = [").unwrap();

        let (cau_hinh, thong_bao) = Config::load(&tep);
        assert_eq!(cau_hinh, Config::default());
        assert!(thong_bao.is_some());
    }

    #[test]
    fn luu_roi_doc_lai() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        let cau_hinh = Config {
            source: SourceKind::Rtsp("rtsp://10.0.0.5/s1".to_owned()),
            sensitivity: 0.1,
            cooldown_secs: 30,
            capture_dir: "D:/anh".to_owned(),
            auto_capture: false,
            max_capture_bytes: 1_000_000,
            line: Some([0.5, 0.2, 0.5, 0.8]),
            capture_on_cross: true,
            ai_enabled: false,
            count_class: 39,
            capture_on_count: true,
            line_by_ai: true,
        };

        cau_hinh.save(&tep).unwrap();

        assert_eq!(Config::load(&tep), (cau_hinh, None));
    }

    #[test]
    fn luu_roi_doc_lai_moi_loai_nguon() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        let cac_nguon = [
            SourceKind::Webcam("Máy ảnh \"A\"".to_owned()),
            SourceKind::Rtsp("rtsp://10.0.0.5/s1".to_owned()),
            SourceKind::File(std::path::PathBuf::from("D:/video/thu.mp4")),
        ];

        for nguon in cac_nguon {
            let cau_hinh = Config {
                source: nguon,
                ..Config::default()
            };
            cau_hinh.save(&tep).unwrap();
            assert_eq!(Config::load(&tep), (cau_hinh, None));
        }
    }

    #[test]
    fn file_cu_ghi_source_la_ten_webcam() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        std::fs::write(&tep, "source = \"Webcam cũ\"\ncooldown_secs = 10\n").unwrap();

        let (cau_hinh, thong_bao) = Config::load(&tep);
        assert_eq!(cau_hinh.source, SourceKind::Webcam("Webcam cũ".to_owned()));
        assert_eq!(cau_hinh.cooldown_secs, 10);
        assert!(thong_bao.is_none());
    }

    #[test]
    fn thieu_truong_thi_lay_mac_dinh() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        std::fs::write(&tep, "cooldown_secs = 10\n").unwrap();

        let (cau_hinh, thong_bao) = Config::load(&tep);
        assert_eq!(cau_hinh.cooldown_secs, 10);
        assert_eq!(cau_hinh.source, Config::default().source);
        assert!(thong_bao.is_none());
    }

    #[test]
    fn chua_ve_vach_thi_khong_ghi_dong_line() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        Config::default().save(&tep).unwrap();

        // Chỉ xét dòng `line = …`; dòng `line_by_ai` là cài đặt khác.
        let noi_dung = std::fs::read_to_string(&tep).unwrap();
        assert!(!noi_dung.lines().any(|dong| dong.starts_with("line =")));
        assert_eq!(Config::load(&tep), (Config::default(), None));
    }

    #[test]
    fn vach_sai_trong_file_duoc_sua_hoac_bo() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");

        std::fs::write(&tep, "line = [-0.5, 0.2, 1.5, 0.8]\n").unwrap();
        assert_eq!(Config::load(&tep).0.line, Some([0.0, 0.2, 1.0, 0.8]));

        std::fs::write(&tep, "line = [nan, 0.2, 0.5, inf]\n").unwrap();
        let (cau_hinh, thong_bao) = Config::load(&tep);
        assert_eq!(cau_hinh.line, None);
        assert!(thong_bao.is_none());

        // Sai số lượng số: cả file bị coi là hỏng, có thông báo.
        std::fs::write(&tep, "line = [0.1, 0.2]\n").unwrap();
        let (cau_hinh, thong_bao) = Config::load(&tep);
        assert_eq!(cau_hinh, Config::default());
        assert!(thong_bao.is_some());
    }

    #[test]
    fn loai_vat_ngoai_80_loai_bi_kep() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        std::fs::write(&tep, "count_class = 500\n").unwrap();
        assert_eq!(Config::load(&tep).0.count_class, 79);
    }

    #[test]
    fn gia_tri_ngoai_khoang_bi_kep() {
        let thu_muc = tempfile::tempdir().unwrap();
        let tep = thu_muc.path().join("config.toml");
        std::fs::write(&tep, "sensitivity = 5.0\ncooldown_secs = 0\n").unwrap();

        let (cau_hinh, _) = Config::load(&tep);
        assert_eq!(cau_hinh.sensitivity, 0.2);
        assert_eq!(cau_hinh.cooldown_secs, 1);
    }
}
