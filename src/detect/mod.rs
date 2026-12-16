// Bước C5 mới gọi tới hai phần này; tới đó thì bỏ các dòng `allow`.
#[allow(dead_code)]
pub mod decode;
#[allow(dead_code)]
pub mod preprocess;

use ort::environment::Environment;
use ort::session::Session;
use std::path::Path;

/// Tên file mô hình, đặt cạnh ứng dụng.
pub const TEN_MO_HINH: &str = "yolox_tiny.onnx";

/// Kích thước dữ liệu của YOLOX-tiny: 1 hình, 3 kênh màu, 416×416 điểm ảnh.
pub const KICH_THUOC_VAO: [i64; 4] = [1, 3, 416, 416];
/// Đầu ra: 3549 ô dự đoán, mỗi ô 85 số (4 toạ độ + 1 điểm "có vật" + 80 điểm loại).
pub const KICH_THUOC_RA: [i64; 3] = [1, 3549, 85];

/// Bộ đếm vật bằng mô hình AI.
pub struct ObjectCounter {
    session: Session,
    /// Môi trường của ONNX Runtime phải sống lâu bằng phiên chạy mô hình.
    _moi_truong: Environment,
}

impl ObjectCounter {
    /// Nạp mô hình từ file `.onnx`. Báo lỗi nếu thiếu file, file hỏng,
    /// hoặc đó không phải mô hình YOLOX-tiny.
    pub fn load(model: &Path) -> anyhow::Result<ObjectCounter> {
        if !model.is_file() {
            anyhow::bail!("Không tìm thấy {}", model.display());
        }

        let moi_truong = ort::init().build()?;
        let session = Session::builder(&moi_truong)?.commit_from_file(model)?;
        let bo_dem = ObjectCounter {
            session,
            _moi_truong: moi_truong,
        };

        let (vao, ra) = (bo_dem.input_shape(), bo_dem.output_shape());
        if vao != KICH_THUOC_VAO || ra != KICH_THUOC_RA {
            anyhow::bail!(
                "{} không phải mô hình YOLOX-tiny: đầu vào {vao:?}, đầu ra {ra:?}",
                model.display()
            );
        }
        Ok(bo_dem)
    }

    /// Kích thước dữ liệu mô hình nhận vào. Rỗng nếu mô hình không khai báo.
    pub fn input_shape(&self) -> Vec<i64> {
        kich_thuoc(self.session.inputs().first())
    }

    /// Kích thước dữ liệu mô hình trả ra.
    pub fn output_shape(&self) -> Vec<i64> {
        kich_thuoc(self.session.outputs().first())
    }
}

fn kich_thuoc(cong: Option<&ort::value::Outlet>) -> Vec<i64> {
    cong.and_then(|cong| cong.dtype().tensor_shape())
        .map(|kich_thuoc| kich_thuoc.to_vec())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thieu_file_thi_bao_khong_tim_thay() {
        let tam = tempfile::tempdir().unwrap();
        let loi = ObjectCounter::load(&tam.path().join(TEN_MO_HINH))
            .err()
            .expect("thiếu file phải báo lỗi");
        assert!(loi.to_string().contains("Không tìm thấy"));
    }

    #[test]
    fn file_khong_phai_mo_hinh_thi_bao_loi() {
        let tam = tempfile::tempdir().unwrap();
        let tep = tam.path().join(TEN_MO_HINH);
        std::fs::write(&tep, b"day khong phai file onnx").unwrap();
        assert!(ObjectCounter::load(&tep).is_err());
    }

    /// Cần file `yolox_tiny.onnx` thật ở thư mục dự án. File này không nằm trong git
    /// (20 MB), nên máy nào chưa tải thì bài này tự bỏ qua.
    #[test]
    fn nap_mo_hinh_that() {
        let tep = Path::new(TEN_MO_HINH);
        if !tep.is_file() {
            eprintln!("BỎ QUA: chưa có {TEN_MO_HINH} ở thư mục dự án");
            return;
        }
        let bo_dem = ObjectCounter::load(tep).unwrap();
        assert_eq!(bo_dem.input_shape(), [1, 3, 416, 416]);
        assert_eq!(bo_dem.output_shape(), [1, 3549, 85]);
    }
}
