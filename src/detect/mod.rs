pub mod coco;
pub mod decode;
pub mod preprocess;
pub mod stable;

use crate::frame::Frame;
use decode::Detection;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Thứ gì tìm được vật trong một hình thì là một `Detector`.
/// Nhờ `trait` này, luồng phân tích không cần biết nó đang dùng mô hình thật
/// hay một bản giả trong bài kiểm thử.
pub trait Detector: Send {
    fn detect(&mut self, frame: &Frame) -> anyhow::Result<Vec<Detection>>;
}

/// Tên file mô hình, đặt cạnh ứng dụng.
pub const TEN_MO_HINH: &str = "yolox_tiny.onnx";

/// Kích thước dữ liệu của YOLOX-tiny: 1 hình, 3 kênh màu, 416×416 điểm ảnh.
pub const KICH_THUOC_VAO: [i64; 4] = [1, 3, 416, 416];
/// Đầu ra: 3549 ô dự đoán, mỗi ô 85 số (4 toạ độ + 1 điểm "có vật" + 80 điểm loại).
pub const KICH_THUOC_RA: [i64; 3] = [1, 3549, 85];

/// Bộ đếm vật bằng mô hình AI.
pub struct ObjectCounter {
    session: Session,
    ten_dau_ra: String,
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

        let moi_truong = moi_truong()?;
        let session = Session::builder(&moi_truong)?.commit_from_file(model)?;
        let ten_dau_ra = session
            .outputs()
            .first()
            .map(|cong| cong.name().to_owned())
            .unwrap_or_default();
        let bo_dem = ObjectCounter {
            session,
            ten_dau_ra,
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

/// ONNX Runtime chỉ cho phép một môi trường trong cả chương trình,
/// nên tạo một lần rồi các lần nạp mô hình sau dùng lại.
fn moi_truong() -> anyhow::Result<Environment> {
    static KHO: Mutex<Option<Environment>> = Mutex::new(None);

    let mut kho = KHO
        .lock()
        .map_err(|_| anyhow::anyhow!("không khởi tạo được ONNX Runtime"))?;
    if let Some(da_co) = kho.as_ref() {
        return Ok(da_co.clone());
    }
    let moi = ort::init().build()?;
    *kho = Some(moi.clone());
    Ok(moi)
}

impl Detector for ObjectCounter {
    /// Chạy mô hình trên một hình: chuẩn bị hình → mô hình → giải mã → gộp khung trùng.
    fn detect(&mut self, frame: &Frame) -> anyhow::Result<Vec<Detection>> {
        let (du_lieu, ti_le) = preprocess::letterbox(frame, decode::CANH_VAO as u32);
        let dau_vao = TensorRef::from_array_view((KICH_THUOC_VAO, du_lieu.as_slice()))?;

        let ket_qua = self.session.run(ort::inputs![dau_vao])?;
        let dau_ra = ket_qua
            .get(&self.ten_dau_ra)
            .ok_or_else(|| anyhow::anyhow!("mô hình không trả về kết quả"))?;
        let (_, so) = dau_ra.try_extract_tensor::<f32>()?;

        let cac_vat = decode::decode(so, ti_le, decode::NGUONG_DIEM);
        Ok(decode::nms(cac_vat, decode::NGUONG_IOU))
    }
}

/// Mô hình dùng chung giữa nhiều lần kết nối: mỗi lần chỉ một luồng được chạy nó.
impl Detector for Arc<Mutex<ObjectCounter>> {
    fn detect(&mut self, frame: &Frame) -> anyhow::Result<Vec<Detection>> {
        let mut bo_dem = self
            .lock()
            .map_err(|_| anyhow::anyhow!("mô hình đã hỏng sau một lỗi trước đó"))?;
        bo_dem.detect(frame)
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

    /// Chạy cả chuỗi thật trên ảnh mẫu `dog.jpg` của YOLOX (chó, xe đạp, xe tải).
    /// Cần file mô hình và `tests/data/dog.jpg`; hai file này không nằm trong git,
    /// thiếu thì bài này tự bỏ qua.
    #[test]
    fn nhan_ra_vat_trong_anh_mau() {
        let (mo_hinh, anh) = (Path::new(TEN_MO_HINH), Path::new("tests/data/dog.jpg"));
        if !mo_hinh.is_file() || !anh.is_file() {
            eprintln!("BỎ QUA: thiếu {TEN_MO_HINH} hoặc tests/data/dog.jpg");
            return;
        }
        let anh = image::open(anh).unwrap().to_rgb8();
        let (rong, cao) = anh.dimensions();
        let hinh = Frame::from_raw(rong, cao, anh.into_raw()).unwrap();

        let mut bo_dem = ObjectCounter::load(mo_hinh).unwrap();
        let cac_vat = bo_dem.detect(&hinh).unwrap();
        for vat in &cac_vat {
            eprintln!(
                "{:<10} {:.2}  ({:.0}, {:.0}) – ({:.0}, {:.0})",
                coco::ten(vat.class_id),
                vat.score,
                vat.x1,
                vat.y1,
                vat.x2,
                vat.y2
            );
        }

        // Ảnh 768×576: con chó ở nửa trái phía dưới, xe đạp ở giữa.
        let tim = |loai: usize| cac_vat.iter().find(|vat| vat.class_id == loai);
        let cho = tim(16).expect("phải thấy con chó");
        assert!(cho.score > 0.5);
        let tam_cho = ((cho.x1 + cho.x2) / 2.0, (cho.y1 + cho.y2) / 2.0);
        assert!((100.0..350.0).contains(&tam_cho.0) && (250.0..520.0).contains(&tam_cho.1));

        let xe_dap = tim(1).expect("phải thấy xe đạp");
        assert!(xe_dap.score > 0.5);
        assert!(xe_dap.x2 - xe_dap.x1 > 300.0);

        // Mọi khung nằm quanh phạm vi ảnh, và chạy lần hai cho đúng kết quả đó.
        for vat in &cac_vat {
            assert!(vat.x1 > -50.0 && vat.x2 < rong as f32 + 50.0);
            assert!(vat.y1 > -50.0 && vat.y2 < cao as f32 + 50.0);
        }
        assert_eq!(bo_dem.detect(&hinh).unwrap(), cac_vat);
    }

    #[test]
    fn mo_hinh_dung_chung_qua_arc_mutex() {
        let mo_hinh = Path::new(TEN_MO_HINH);
        if !mo_hinh.is_file() {
            eprintln!("BỎ QUA: chưa có {TEN_MO_HINH} ở thư mục dự án");
            return;
        }
        let chung = Arc::new(Mutex::new(ObjectCounter::load(mo_hinh).unwrap()));
        let hinh = Frame::from_raw(64, 48, vec![128; 64 * 48 * 3]).unwrap();

        // Hai tay cầm cùng trỏ tới một mô hình; hình xám trơn thì không có vật nào.
        let (mut mot, mut hai) = (chung.clone(), chung);
        assert!(mot.detect(&hinh).unwrap().is_empty());
        assert!(hai.detect(&hinh).unwrap().is_empty());
    }
}
