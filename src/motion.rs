use crate::frame::Frame;

/// Kích thước hình thu nhỏ dùng để so sánh.
pub const MASK_W: usize = 320;
pub const MASK_H: usize = 180;

/// Một điểm ảnh được coi là "khác nền" khi độ sáng lệch quá mức này (thang 0–255).
const NGUONG_DIEM_ANH: f32 = 25.0;
/// Mỗi hình mới góp 5% vào nền, nên nền thay đổi từ từ theo ánh sáng.
const HE_SO_NEN: f32 = 0.05;
/// Phải vượt ngưỡng liên tiếp bấy nhiêu hình mới tính là chuyển động.
const SO_HINH_LIEN_TIEP: u32 = 3;

pub struct MotionDetector {
    sensitivity: f32,
    nen: Vec<f32>,
    mat_na: Vec<bool>,
    ti_le: f32,
    lien_tiep: u32,
}

impl MotionDetector {
    /// `sensitivity` là tỉ lệ điểm ảnh phải thay đổi, ví dụ 0.02 = 2% khung hình.
    pub fn new(sensitivity: f32) -> MotionDetector {
        MotionDetector {
            sensitivity,
            nen: Vec::new(),
            mat_na: vec![false; MASK_W * MASK_H],
            ti_le: 0.0,
            lien_tiep: 0,
        }
    }

    pub fn set_sensitivity(&mut self, sensitivity: f32) {
        self.sensitivity = sensitivity;
    }

    /// Tỉ lệ điểm ảnh khác nền ở hình gần nhất (0.0–1.0).
    pub fn ratio(&self) -> f32 {
        self.ti_le
    }

    /// Mặt nạ của hình gần nhất: `MASK_W * MASK_H` ô, xếp từng hàng từ trên xuống.
    /// `true` = điểm đó khác nền.
    pub fn mask(&self) -> &[bool] {
        &self.mat_na
    }

    /// Đưa vào một hình mới. Trả về `true` khi đang có chuyển động.
    pub fn update(&mut self, frame: &Frame) -> bool {
        let xam = thu_nho_den_trang(frame);

        // Hình đầu tiên chỉ dùng làm nền.
        if self.nen.is_empty() {
            self.nen = xam;
            return false;
        }

        let mut so_diem_khac = 0;
        for ((nen, moi), o) in self.nen.iter_mut().zip(&xam).zip(&mut self.mat_na) {
            *o = (*moi - *nen).abs() > NGUONG_DIEM_ANH;
            if *o {
                so_diem_khac += 1;
            }
            *nen = *nen * (1.0 - HE_SO_NEN) + *moi * HE_SO_NEN;
        }

        self.ti_le = so_diem_khac as f32 / xam.len() as f32;
        if self.ti_le > self.sensitivity {
            self.lien_tiep += 1;
        } else {
            self.lien_tiep = 0;
        }

        self.lien_tiep >= SO_HINH_LIEN_TIEP
    }
}

/// Thu hình về MASK_W × MASK_H và đổi sang độ sáng (0–255).
fn thu_nho_den_trang(frame: &Frame) -> Vec<f32> {
    let rong = frame.width as usize;
    let cao = frame.height as usize;
    let mut xam = Vec::with_capacity(MASK_W * MASK_H);

    for y in 0..MASK_H {
        let y_goc = y * cao / MASK_H;
        for x in 0..MASK_W {
            let x_goc = x * rong / MASK_W;
            let i = (y_goc * rong + x_goc) * 3;
            let do_ = frame.rgb[i] as f32;
            let xanh_la = frame.rgb[i + 1] as f32;
            let xanh_duong = frame.rgb[i + 2] as f32;
            xam.push(0.299 * do_ + 0.587 * xanh_la + 0.114 * xanh_duong);
        }
    }

    xam
}

#[cfg(test)]
mod tests {
    use super::*;

    const RONG: u32 = 640;
    const CAO: u32 = 360;

    /// Hình xám đều, có thể kèm một khối trắng ở góc trên trái.
    fn hinh(khoi_rong: u32, khoi_cao: u32) -> Frame {
        let mut rgb = vec![128u8; (RONG * CAO * 3) as usize];
        for y in 0..khoi_cao {
            for x in 0..khoi_rong {
                let i = ((y * RONG + x) * 3) as usize;
                rgb[i] = 255;
                rgb[i + 1] = 255;
                rgb[i + 2] = 255;
            }
        }
        Frame::from_raw(RONG, CAO, rgb).unwrap()
    }

    #[test]
    fn hinh_dung_yen() {
        let mut may_do = MotionDetector::new(0.02);
        for _ in 0..10 {
            assert!(!may_do.update(&hinh(0, 0)));
        }
    }

    #[test]
    fn vat_lon_xuat_hien() {
        let mut may_do = MotionDetector::new(0.02);
        for _ in 0..5 {
            may_do.update(&hinh(0, 0));
        }
        // Khối trắng chiếm 25% khung hình.
        assert!(!may_do.update(&hinh(320, 180)));
        assert!(!may_do.update(&hinh(320, 180)));
        assert!(may_do.update(&hinh(320, 180)));
        assert!((may_do.ratio() - 0.25).abs() < 0.01);
    }

    #[test]
    fn mat_na_dung_kich_thuoc() {
        let mut may_do = MotionDetector::new(0.02);
        // Chưa có hình nào: mặt nạ đã đủ kích thước và toàn `false`.
        assert_eq!(may_do.mask().len(), MASK_W * MASK_H);
        assert!(may_do.mask().iter().all(|o| !o));

        may_do.update(&hinh(0, 0));
        may_do.update(&hinh(0, 0));
        assert_eq!(may_do.mask().len(), MASK_W * MASK_H);
        assert!(may_do.mask().iter().all(|o| !o));
    }

    #[test]
    fn mat_na_co_khoi_trang() {
        let mut may_do = MotionDetector::new(0.02);
        for _ in 0..5 {
            may_do.update(&hinh(0, 0));
        }
        // Khối trắng 320×180 trên hình 640×360 = nửa trái của nửa trên mặt nạ.
        may_do.update(&hinh(320, 180));

        let mat_na = may_do.mask();
        let so_o_bat = mat_na.iter().filter(|o| **o).count();
        assert_eq!(so_o_bat, MASK_W * MASK_H / 4);
        assert!(mat_na[0]); // góc trên trái: trong khối
        assert!(mat_na[(MASK_H / 2 - 1) * MASK_W + MASK_W / 2 - 1]); // góc dưới phải của khối
        assert!(!mat_na[MASK_W / 2]); // ngay bên phải khối
        assert!(!mat_na[(MASK_H / 2) * MASK_W]); // ngay bên dưới khối
    }

    #[test]
    fn nhieu_nho() {
        let mut may_do = MotionDetector::new(0.02);
        for _ in 0..5 {
            may_do.update(&hinh(0, 0));
        }
        // Khối 48×24 chỉ chiếm 0.5% khung hình.
        for _ in 0..10 {
            assert!(!may_do.update(&hinh(48, 24)));
        }
    }

    #[test]
    fn chop_mot_hinh() {
        let mut may_do = MotionDetector::new(0.02);
        for _ in 0..5 {
            may_do.update(&hinh(0, 0));
        }
        assert!(!may_do.update(&hinh(320, 180)));
        for _ in 0..5 {
            assert!(!may_do.update(&hinh(0, 0)));
        }
    }

    #[test]
    fn doi_do_nhay() {
        let mut may_do = MotionDetector::new(0.5);
        for _ in 0..5 {
            may_do.update(&hinh(0, 0));
        }
        // 25% < 50% nên chưa tính là chuyển động.
        for _ in 0..3 {
            assert!(!may_do.update(&hinh(320, 180)));
        }
        may_do.set_sensitivity(0.02);
        for _ in 0..2 {
            may_do.update(&hinh(320, 180));
        }
        assert!(may_do.update(&hinh(320, 180)));
    }
}
