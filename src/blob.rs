use std::collections::VecDeque;

/// Cụm nhỏ hơn bấy nhiêu điểm ảnh (trên mặt nạ 320×180) bị coi là nhiễu.
pub const DIEN_TICH_NHO_NHAT: u32 = 150;

/// Một cụm điểm chuyển động liền nhau. Toạ độ chuẩn hoá 0–1:
/// x theo chiều rộng, y theo chiều cao, gốc ở góc trên trái.
#[derive(Debug, Clone, PartialEq)]
pub struct Blob {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    /// Tâm của cụm (trung bình vị trí các điểm).
    pub cx: f32,
    pub cy: f32,
    /// Số điểm ảnh của cụm trên mặt nạ.
    pub area: u32,
}

/// Gom các ô `true` kề nhau (trên, dưới, trái, phải) thành từng cụm.
/// `mask` dài `w * h`, xếp từng hàng từ trên xuống. Cụm nhỏ hơn `min_area` bị bỏ.
pub fn find_blobs(mask: &[bool], w: usize, h: usize, min_area: u32) -> Vec<Blob> {
    // Mặt nạ sai kích thước thì không có gì để tìm, thay vì đọc ra ngoài mảng.
    if w == 0 || h == 0 || mask.len() != w * h {
        return Vec::new();
    }

    let mut da_xem = vec![false; mask.len()];
    let mut hang_doi = VecDeque::new();
    let mut cac_cum = Vec::new();

    for bat_dau in 0..mask.len() {
        if !mask[bat_dau] || da_xem[bat_dau] {
            continue;
        }

        // Loang từ ô này ra mọi ô `true` nối liền với nó.
        let (mut x_nho, mut x_lon) = (usize::MAX, 0);
        let (mut y_nho, mut y_lon) = (usize::MAX, 0);
        let (mut tong_x, mut tong_y) = (0u64, 0u64);
        let mut dien_tich = 0u32;

        da_xem[bat_dau] = true;
        hang_doi.push_back(bat_dau);

        while let Some(o) = hang_doi.pop_front() {
            let (x, y) = (o % w, o / w);
            x_nho = x_nho.min(x);
            x_lon = x_lon.max(x);
            y_nho = y_nho.min(y);
            y_lon = y_lon.max(y);
            tong_x += x as u64;
            tong_y += y as u64;
            dien_tich += 1;

            // Bốn ô kề; ô ở mép thì thiếu hàng xóm phía ngoài.
            let hang_xom = [
                (x > 0).then(|| o - 1),
                (x + 1 < w).then(|| o + 1),
                (y > 0).then(|| o - w),
                (y + 1 < h).then(|| o + w),
            ];
            for ke in hang_xom.into_iter().flatten() {
                if mask[ke] && !da_xem[ke] {
                    da_xem[ke] = true;
                    hang_doi.push_back(ke);
                }
            }
        }

        if dien_tich < min_area {
            continue;
        }

        // Mỗi ô rộng 1/w; tâm ô nằm ở giữa nên cộng thêm 0.5.
        let so_o = dien_tich as f32;
        cac_cum.push(Blob {
            x1: x_nho as f32 / w as f32,
            y1: y_nho as f32 / h as f32,
            x2: (x_lon + 1) as f32 / w as f32,
            y2: (y_lon + 1) as f32 / h as f32,
            cx: (tong_x as f32 / so_o + 0.5) / w as f32,
            cy: (tong_y as f32 / so_o + 0.5) / h as f32,
            area: dien_tich,
        });
    }

    cac_cum
}

#[cfg(test)]
mod tests {
    use super::*;

    const RONG: usize = 20;
    const CAO: usize = 10;

    /// Mặt nạ 20×10 với các hình chữ nhật `(x, y, rộng, cao)` được bật.
    fn mat_na(cac_khoi: &[(usize, usize, usize, usize)]) -> Vec<bool> {
        let mut mat_na = vec![false; RONG * CAO];
        for &(x0, y0, rong, cao) in cac_khoi {
            for y in y0..y0 + cao {
                for x in x0..x0 + rong {
                    mat_na[y * RONG + x] = true;
                }
            }
        }
        mat_na
    }

    fn gan_bang(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn khong_co_gi() {
        assert!(find_blobs(&mat_na(&[]), RONG, CAO, 1).is_empty());
    }

    #[test]
    fn mot_cum() {
        // Khối 4×2 tại cột 2–5, hàng 3–4.
        let cac_cum = find_blobs(&mat_na(&[(2, 3, 4, 2)]), RONG, CAO, 1);
        assert_eq!(cac_cum.len(), 1);

        let cum = &cac_cum[0];
        assert_eq!(cum.area, 8);
        assert!(gan_bang(cum.x1, 0.1) && gan_bang(cum.x2, 0.3));
        assert!(gan_bang(cum.y1, 0.3) && gan_bang(cum.y2, 0.5));
        assert!(gan_bang(cum.cx, 0.2) && gan_bang(cum.cy, 0.4));
    }

    #[test]
    fn hai_cum_tach_roi() {
        let cac_cum = find_blobs(&mat_na(&[(0, 0, 3, 3), (10, 5, 4, 4)]), RONG, CAO, 1);
        assert_eq!(cac_cum.len(), 2);
        assert_eq!(cac_cum[0].area, 9);
        assert_eq!(cac_cum[1].area, 16);
    }

    #[test]
    fn cum_nho_bi_bo() {
        let hinh = mat_na(&[(0, 0, 3, 3), (10, 5, 4, 4)]);
        // Ngưỡng 10: cụm 9 điểm bị bỏ, cụm 16 điểm còn lại.
        let cac_cum = find_blobs(&hinh, RONG, CAO, 10);
        assert_eq!(cac_cum.len(), 1);
        assert_eq!(cac_cum[0].area, 16);

        assert!(find_blobs(&hinh, RONG, CAO, 17).is_empty());
    }

    #[test]
    fn cham_cheo_khong_noi() {
        // Hai ô chỉ chạm nhau ở góc.
        let cac_cum = find_blobs(&mat_na(&[(4, 4, 1, 1), (5, 5, 1, 1)]), RONG, CAO, 1);
        assert_eq!(cac_cum.len(), 2);
    }

    #[test]
    fn hinh_chu_l_la_mot_cum() {
        // Hai khối nối nhau thành chữ L: tâm không nằm giữa khung bao.
        let cac_cum = find_blobs(&mat_na(&[(0, 0, 1, 4), (1, 3, 3, 1)]), RONG, CAO, 1);
        assert_eq!(cac_cum.len(), 1);
        assert_eq!(cac_cum[0].area, 7);
        assert!(gan_bang(cac_cum[0].x2, 0.2) && gan_bang(cac_cum[0].y2, 0.4));
    }

    #[test]
    fn cum_sat_mep_khong_tran_sang_hang_khac() {
        // Ô cuối hàng 0 và ô đầu hàng 1 nằm cạnh nhau trong mảng nhưng không kề nhau trên hình.
        let cac_cum = find_blobs(&mat_na(&[(RONG - 1, 0, 1, 1), (0, 1, 1, 1)]), RONG, CAO, 1);
        assert_eq!(cac_cum.len(), 2);
    }

    #[test]
    fn phu_kin_ca_hinh() {
        let cac_cum = find_blobs(&[true; RONG * CAO], RONG, CAO, 1);
        assert_eq!(cac_cum.len(), 1);
        assert_eq!(cac_cum[0].area, (RONG * CAO) as u32);
        assert!(gan_bang(cac_cum[0].x2, 1.0) && gan_bang(cac_cum[0].y2, 1.0));
        assert!(gan_bang(cac_cum[0].cx, 0.5) && gan_bang(cac_cum[0].cy, 0.5));
    }

    #[test]
    fn mat_na_sai_kich_thuoc() {
        assert!(find_blobs(&[true; 7], RONG, CAO, 1).is_empty());
        assert!(find_blobs(&[], 0, 0, 1).is_empty());
    }
}
