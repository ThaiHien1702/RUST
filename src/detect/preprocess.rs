use crate::frame::Frame;

/// Giá trị xám dùng để đệm phần hình vuông không có hình (theo YOLOX).
const GIA_TRI_DEM: f32 = 114.0;

/// Chuẩn bị một hình cho YOLOX, làm đúng như hàm `preproc` trong mã chính thức:
/// thu nhỏ giữ tỉ lệ cho vừa ô vuông `size`×`size`, đặt ở góc trên trái,
/// phần còn lại đệm giá trị 114.
///
/// Trả về:
/// - mảng `3 * size * size` số, xếp theo kênh rồi mới tới hàng và cột (CHW),
///   thứ tự kênh xanh dương – xanh lá – đỏ (BGR), giá trị giữ thang 0–255;
/// - tỉ lệ thu nhỏ: toạ độ trên hình gốc × tỉ lệ = toạ độ mô hình nhìn thấy.
pub fn letterbox(frame: &Frame, size: u32) -> (Vec<f32>, f32) {
    let canh = size as usize;
    let (rong, cao) = (frame.width as usize, frame.height as usize);
    let dien_tich = canh * canh;
    let mut du_lieu = vec![GIA_TRI_DEM; 3 * dien_tich];
    if rong == 0 || cao == 0 || canh == 0 {
        return (du_lieu, 1.0);
    }

    let ti_le = (size as f32 / frame.width as f32).min(size as f32 / frame.height as f32);
    // Cắt phần lẻ như `int()` bên Python; ít nhất 1 điểm để hình rất dẹt không biến mất.
    let rong_moi = ((rong as f32 * ti_le) as usize).clamp(1, canh);
    let cao_moi = ((cao as f32 * ti_le) as usize).clamp(1, canh);

    // Mỗi điểm của hình mới ứng với một vị trí (thường là số lẻ) trên hình gốc.
    let buoc_x = rong as f32 / rong_moi as f32;
    let buoc_y = cao as f32 / cao_moi as f32;

    for y in 0..cao_moi {
        let (y0, y1, phan_y) = vi_tri_goc(y, buoc_y, cao);
        for x in 0..rong_moi {
            let (x0, x1, phan_x) = vi_tri_goc(x, buoc_x, rong);
            let o = y * canh + x;

            for kenh in 0..3 {
                // Pha trộn bốn điểm gốc quanh vị trí đó theo khoảng cách (nội suy song tuyến).
                let diem = |xx: usize, yy: usize| frame.rgb[(yy * rong + xx) * 3 + kenh] as f32;
                let tren = diem(x0, y0) * (1.0 - phan_x) + diem(x1, y0) * phan_x;
                let duoi = diem(x0, y1) * (1.0 - phan_x) + diem(x1, y1) * phan_x;
                let gia_tri = (tren * (1.0 - phan_y) + duoi * phan_y).round();

                // Hình gốc xếp đỏ–lá–dương; mô hình muốn dương–lá–đỏ, nên kênh 0 ↔ kênh 2.
                du_lieu[(2 - kenh) * dien_tich + o] = gia_tri;
            }
        }
    }

    (du_lieu, ti_le)
}

/// Với điểm thứ `i` của hình mới: hai điểm gốc kề hai bên và phần lẻ giữa chúng.
/// Tâm điểm ảnh nằm ở giữa ô (cộng 0.5), giống cách OpenCV thu phóng hình.
fn vi_tri_goc(i: usize, buoc: f32, so_diem: usize) -> (usize, usize, f32) {
    let vi_tri = ((i as f32 + 0.5) * buoc - 0.5).clamp(0.0, (so_diem - 1) as f32);
    let truoc = vi_tri.floor() as usize;
    let sau = (truoc + 1).min(so_diem - 1);
    (truoc, sau, vi_tri - truoc as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANH: usize = 416;
    const DIEN_TICH: usize = CANH * CANH;

    fn hinh_mot_mau(rong: u32, cao: u32, mau: [u8; 3]) -> Frame {
        let rgb = mau.repeat((rong * cao) as usize);
        Frame::from_raw(rong, cao, rgb).unwrap()
    }

    /// Giá trị tại (kênh, hàng, cột) của mảng CHW.
    fn tai(du_lieu: &[f32], kenh: usize, y: usize, x: usize) -> f32 {
        du_lieu[kenh * DIEN_TICH + y * CANH + x]
    }

    #[test]
    fn do_dai_dau_ra() {
        let (du_lieu, _) = letterbox(&hinh_mot_mau(1920, 1080, [0, 0, 0]), 416);
        assert_eq!(du_lieu.len(), 3 * 416 * 416);
    }

    #[test]
    fn ti_le_1920x1080() {
        let (_, ti_le) = letterbox(&hinh_mot_mau(1920, 1080, [0, 0, 0]), 416);
        assert!((ti_le - 416.0 / 1920.0).abs() < 1e-6);
    }

    #[test]
    fn ti_le_theo_canh_dai_hon() {
        // Hình ngang: chiều rộng quyết định. Hình dọc: chiều cao quyết định.
        let (_, ngang) = letterbox(&hinh_mot_mau(640, 480, [0, 0, 0]), 416);
        let (_, doc) = letterbox(&hinh_mot_mau(480, 640, [0, 0, 0]), 416);
        assert!((ngang - 0.65).abs() < 1e-6);
        assert!((doc - 0.65).abs() < 1e-6);
    }

    #[test]
    fn vung_dem_la_114() {
        let (du_lieu, _) = letterbox(&hinh_mot_mau(1920, 1080, [0, 0, 0]), 416);
        // Điểm cuối cùng nằm ở góc dưới phải, ngoài phần có hình.
        assert_eq!(*du_lieu.last().unwrap(), 114.0);
    }

    #[test]
    fn hinh_nam_o_goc_tren_trai() {
        // 640×480 thu còn 416×312: hàng 0–311 là hình (đen), từ hàng 312 là phần đệm.
        let (du_lieu, _) = letterbox(&hinh_mot_mau(640, 480, [0, 0, 0]), 416);
        for kenh in 0..3 {
            assert_eq!(tai(&du_lieu, kenh, 0, 0), 0.0);
            assert_eq!(tai(&du_lieu, kenh, 311, 415), 0.0);
            assert_eq!(tai(&du_lieu, kenh, 312, 0), 114.0);
            assert_eq!(tai(&du_lieu, kenh, 415, 415), 114.0);
        }

        // Hình dọc thì phần đệm nằm bên phải.
        let (du_lieu, _) = letterbox(&hinh_mot_mau(480, 640, [0, 0, 0]), 416);
        assert_eq!(tai(&du_lieu, 0, 415, 311), 0.0);
        assert_eq!(tai(&du_lieu, 0, 415, 312), 114.0);
    }

    #[test]
    fn thu_tu_kenh_la_bgr() {
        // Hình gốc: đỏ = 10, xanh lá = 20, xanh dương = 30.
        let (du_lieu, _) = letterbox(&hinh_mot_mau(640, 480, [10, 20, 30]), 416);
        assert_eq!(tai(&du_lieu, 0, 100, 100), 30.0); // kênh 0 = xanh dương
        assert_eq!(tai(&du_lieu, 1, 100, 100), 20.0); // kênh 1 = xanh lá
        assert_eq!(tai(&du_lieu, 2, 100, 100), 10.0); // kênh 2 = đỏ
    }

    #[test]
    fn giu_thang_0_den_255() {
        let (du_lieu, _) = letterbox(&hinh_mot_mau(640, 480, [255, 255, 255]), 416);
        assert_eq!(tai(&du_lieu, 0, 0, 0), 255.0);
        assert!(
            du_lieu
                .iter()
                .all(|gia_tri| (0.0..=255.0).contains(gia_tri))
        );
    }

    #[test]
    fn giu_dung_vi_tri_trong_hinh() {
        // Nửa trái đen, nửa phải trắng: sau khi thu nhỏ ranh giới vẫn ở giữa phần có hình.
        let (rong, cao) = (640u32, 480u32);
        let mut rgb = vec![0u8; (rong * cao * 3) as usize];
        for y in 0..cao {
            for x in rong / 2..rong {
                let i = ((y * rong + x) * 3) as usize;
                rgb[i..i + 3].fill(255);
            }
        }
        let (du_lieu, _) = letterbox(&Frame::from_raw(rong, cao, rgb).unwrap(), 416);

        assert_eq!(tai(&du_lieu, 0, 150, 100), 0.0);
        assert_eq!(tai(&du_lieu, 0, 150, 300), 255.0);
        // Ranh giới ở cột 208 (= 320 × 0.65): hai bên cách vài điểm đã rõ đen/trắng.
        assert_eq!(tai(&du_lieu, 0, 150, 205), 0.0);
        assert_eq!(tai(&du_lieu, 0, 150, 211), 255.0);
    }

    #[test]
    fn hinh_nho_duoc_phong_to() {
        // 100×50 phóng lên 416×208, tỉ lệ 4.16.
        let (du_lieu, ti_le) = letterbox(&hinh_mot_mau(100, 50, [10, 20, 30]), 416);
        assert!((ti_le - 4.16).abs() < 1e-6);
        assert_eq!(tai(&du_lieu, 0, 207, 415), 30.0);
        assert_eq!(tai(&du_lieu, 0, 208, 0), 114.0);
    }

    #[test]
    fn hinh_rat_det_khong_lam_hong() {
        // 2000×2 thu còn 416×0 nếu cắt phần lẻ; phải giữ lại ít nhất một hàng và không văng.
        let (du_lieu, _) = letterbox(&hinh_mot_mau(2000, 2, [10, 20, 30]), 416);
        assert_eq!(du_lieu.len(), 3 * DIEN_TICH);
        assert_eq!(tai(&du_lieu, 0, 0, 0), 30.0);
        assert_eq!(tai(&du_lieu, 0, 1, 0), 114.0);
    }
}
