/// Cạnh của hình vuông đưa vào mô hình.
pub const CANH_VAO: usize = 416;
/// Mô hình dự đoán trên ba lưới, ô lưới rộng 8, 16 rồi 32 điểm ảnh (đúng thứ tự này).
const CAC_BUOC: [usize; 3] = [8, 16, 32];
/// Mỗi dòng kết quả: cx, cy, rộng, cao, điểm "có vật", rồi 80 điểm loại.
pub const SO_COT: usize = 85;
/// Tổng số dòng: 52² + 26² + 13².
pub const SO_DONG: usize = 3549;
/// Vật có điểm thấp hơn mức này bị bỏ qua.
pub const NGUONG_DIEM: f32 = 0.3;
/// Hai khung cùng loại chồng nhau quá mức này thì coi là cùng một vật.
pub const NGUONG_IOU: f32 = 0.45;

/// Một vật mô hình tìm thấy. Toạ độ tính bằng điểm ảnh trên hình gốc.
#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    /// Độ tin cậy 0–1: điểm "có vật" × điểm của loại cao nhất.
    pub score: f32,
    /// Số thứ tự loại trong 80 loại của bộ COCO (0 = người).
    pub class_id: usize,
}

/// Đổi mảng số thô của YOLOX thành danh sách vật, theo `demo_postprocess` của mã chính thức.
///
/// `output` là `SO_DONG * SO_COT` số. `ratio` là tỉ lệ thu nhỏ do `letterbox` trả về,
/// dùng để đưa toạ độ về hình gốc. Chỉ giữ vật có điểm từ `score_thr` trở lên.
pub fn decode(output: &[f32], ratio: f32, score_thr: f32) -> Vec<Detection> {
    // Dữ liệu sai kích thước hoặc tỉ lệ vô lý: không đoán mò.
    if output.len() != SO_DONG * SO_COT || !ratio.is_finite() || ratio <= 0.0 {
        return Vec::new();
    }

    // Mỗi dòng ứng với một ô lưới; `as_chunks` cắt mảng thành từng dòng 85 số.
    cac_o_luoi()
        .zip(output.as_chunks::<SO_COT>().0)
        .filter_map(|((cot, hang, buoc), dong)| {
            // Loại có điểm cao nhất trong 80 loại.
            let (class_id, diem_loai) = dong[5..]
                .iter()
                .copied()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            let score = dong[4] * diem_loai;
            // So sánh kiểu này cũng loại luôn điểm NaN.
            if score.is_nan() || score < score_thr {
                return None;
            }

            // Mô hình cho vị trí lệch so với góc ô lưới, và log của kích thước.
            let cx = (dong[0] + cot as f32) * buoc as f32;
            let cy = (dong[1] + hang as f32) * buoc as f32;
            let rong = dong[2].exp() * buoc as f32;
            let cao = dong[3].exp() * buoc as f32;

            let vat = Detection {
                x1: (cx - rong / 2.0) / ratio,
                y1: (cy - cao / 2.0) / ratio,
                x2: (cx + rong / 2.0) / ratio,
                y2: (cy + cao / 2.0) / ratio,
                score,
                class_id,
            };
            let hop_le = [vat.x1, vat.y1, vat.x2, vat.y2]
                .iter()
                .all(|so| so.is_finite());
            hop_le.then_some(vat)
        })
        .collect()
}

/// Các ô lưới `(cột, hàng, bước)` theo đúng thứ tự dòng của kết quả:
/// hết lưới bước 8 tới bước 16 rồi 32; trong mỗi lưới đi từng hàng, trái sang phải.
fn cac_o_luoi() -> impl Iterator<Item = (usize, usize, usize)> {
    CAC_BUOC.into_iter().flat_map(|buoc| {
        let so_o = CANH_VAO / buoc;
        (0..so_o).flat_map(move |hang| (0..so_o).map(move |cot| (cot, hang, buoc)))
    })
}

/// Mức chồng nhau của hai khung: diện tích phần chung chia diện tích phần hợp.
/// 0 = không chạm nhau, 1 = trùng khít.
pub fn iou(a: &Detection, b: &Detection) -> f32 {
    let rong_chung = (a.x2.min(b.x2) - a.x1.max(b.x1)).max(0.0);
    let cao_chung = (a.y2.min(b.y2) - a.y1.max(b.y1)).max(0.0);
    let chung = rong_chung * cao_chung;

    let dien_tich = |d: &Detection| (d.x2 - d.x1).max(0.0) * (d.y2 - d.y1).max(0.0);
    let hop = dien_tich(a) + dien_tich(b) - chung;
    if hop > 0.0 { chung / hop } else { 0.0 }
}

/// Gộp khung trùng: một vật thật thường được nhiều ô lưới cạnh nhau cùng báo.
/// Giữ khung điểm cao nhất, bỏ các khung **cùng loại** chồng lên nó quá `iou_thr`.
/// Kết quả xếp theo điểm từ cao xuống thấp.
pub fn nms(mut dets: Vec<Detection>, iou_thr: f32) -> Vec<Detection> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));

    let mut giu_lai: Vec<Detection> = Vec::new();
    for vat in dets {
        let bi_trung = giu_lai
            .iter()
            .any(|da_giu| da_giu.class_id == vat.class_id && iou(da_giu, &vat) > iou_thr);
        if !bi_trung {
            giu_lai.push(vat);
        }
    }
    giu_lai
}

/// Số vật thuộc một loại trong danh sách mô hình trả về.
pub fn count_class(dets: &[Detection], class_id: usize) -> usize {
    dets.iter().filter(|vat| vat.class_id == class_id).count()
}

/// Tâm của các vật thuộc một loại, theo toạ độ 0–1 trên hình `frame_w`×`frame_h`.
/// Đây là thứ bộ theo dõi cần: nó không quan tâm tâm đến từ AI hay từ cụm chuyển động.
pub fn centers(dets: &[Detection], class_id: usize, frame_w: u32, frame_h: u32) -> Vec<(f32, f32)> {
    if frame_w == 0 || frame_h == 0 {
        return Vec::new();
    }
    let (rong, cao) = (frame_w as f32, frame_h as f32);
    dets.iter()
        .filter(|vat| vat.class_id == class_id)
        .map(|vat| {
            let cx = (vat.x1 + vat.x2) / 2.0 / rong;
            let cy = (vat.y1 + vat.y2) / 2.0 / cao;
            (cx.clamp(0.0, 1.0), cy.clamp(0.0, 1.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tam_chi_lay_loai_dang_chon() {
        let khung = |x1, y1, x2, y2, class_id| Detection {
            x1,
            y1,
            x2,
            y2,
            score: 0.9,
            class_id,
        };
        let cac_vat = [
            khung(100.0, 50.0, 300.0, 250.0, 0),
            khung(400.0, 100.0, 600.0, 300.0, 39),
        ];
        // Hình 800×400: khung người có tâm (200, 150) → (0.25, 0.375).
        assert_eq!(centers(&cac_vat, 0, 800, 400), [(0.25, 0.375)]);
        assert_eq!(centers(&cac_vat, 39, 800, 400), [(0.625, 0.5)]);
        assert!(centers(&cac_vat, 41, 800, 400).is_empty());
    }

    #[test]
    fn tam_khong_ra_ngoai_hinh() {
        // Khung lấn ra ngoài mép hình thì tâm vẫn được kéo về trong khoảng 0–1.
        let lan_ra = [Detection {
            x1: -300.0,
            y1: 300.0,
            x2: 100.0,
            y2: 700.0,
            score: 0.9,
            class_id: 0,
        }];
        assert_eq!(centers(&lan_ra, 0, 800, 400), [(0.0, 1.0)]);
        assert!(centers(&lan_ra, 0, 0, 0).is_empty());
    }

    #[test]
    fn dem_chi_tinh_loai_dang_chon() {
        let vat = |class_id| Detection {
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
            score: 0.9,
            class_id,
        };
        let cac_vat = [vat(0), vat(39), vat(0)];
        assert_eq!(count_class(&cac_vat, 0), 2);
        assert_eq!(count_class(&cac_vat, 39), 1);
        assert_eq!(count_class(&cac_vat, 41), 0);
        assert_eq!(count_class(&[], 0), 0);
    }

    fn ket_qua_rong() -> Vec<f32> {
        vec![0.0; SO_DONG * SO_COT]
    }

    /// Ghi một dòng dự đoán vào mảng kết quả.
    fn dat_dong(output: &mut [f32], dong: usize, so: [f32; 5], loai: usize, diem_loai: f32) {
        let dau = dong * SO_COT;
        output[dau..dau + 5].copy_from_slice(&so);
        output[dau + 5 + loai] = diem_loai;
    }

    fn gan_bang(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn luoi_co_dung_so_o_va_thu_tu() {
        let cac_o: Vec<_> = cac_o_luoi().collect();
        assert_eq!(cac_o.len(), SO_DONG);
        assert_eq!(cac_o[0], (0, 0, 8));
        assert_eq!(cac_o[1], (1, 0, 8)); // cột tăng trước
        assert_eq!(cac_o[52], (0, 1, 8)); // hết 52 cột mới sang hàng kế
        assert_eq!(cac_o[2704], (0, 0, 16)); // 52² ô đầu thuộc lưới bước 8
        assert_eq!(cac_o[2704 + 676], (0, 0, 32)); // rồi 26² ô lưới bước 16
        assert_eq!(cac_o[3548], (12, 12, 32));
    }

    #[test]
    fn toan_0_thi_khong_co_gi() {
        assert!(decode(&ket_qua_rong(), 1.0, NGUONG_DIEM).is_empty());
    }

    #[test]
    fn mot_dong_dung_tay() {
        let mut output = ket_qua_rong();
        // Lưới bước 16, hàng 3, cột 5. Rộng = e^ln2 × 16 = 32, cao = e^ln4 × 16 = 64.
        let dong = 2704 + 3 * 26 + 5;
        dat_dong(
            &mut output,
            dong,
            [0.5, 0.25, 2f32.ln(), 4f32.ln(), 0.9],
            17,
            0.8,
        );

        // Tâm trên hình 416: ((0.5+5)×16, (0.25+3)×16) = (88, 52). Tỉ lệ 0.5 → nhân đôi.
        let cac_vat = decode(&output, 0.5, NGUONG_DIEM);
        assert_eq!(cac_vat.len(), 1);
        let vat = &cac_vat[0];
        assert!(gan_bang(vat.x1, 144.0) && gan_bang(vat.y1, 40.0));
        assert!(gan_bang(vat.x2, 208.0) && gan_bang(vat.y2, 168.0));
        assert!(gan_bang(vat.score, 0.72));
        assert_eq!(vat.class_id, 17);
    }

    #[test]
    fn dong_dau_va_dong_cuoi() {
        let mut output = ket_qua_rong();
        // Kích thước log = 0 → rộng = cao = 1 ô lưới.
        dat_dong(&mut output, 0, [0.5, 0.5, 0.0, 0.0, 1.0], 0, 1.0);
        dat_dong(&mut output, SO_DONG - 1, [0.5, 0.5, 0.0, 0.0, 1.0], 79, 1.0);

        let cac_vat = decode(&output, 1.0, NGUONG_DIEM);
        assert_eq!(cac_vat.len(), 2);
        // Ô (0,0) bước 8: tâm (4, 4), khung 8×8.
        assert_eq!(
            (cac_vat[0].x1, cac_vat[0].y1, cac_vat[0].x2, cac_vat[0].y2),
            (0.0, 0.0, 8.0, 8.0)
        );
        assert_eq!(cac_vat[0].class_id, 0);
        // Ô (12,12) bước 32: tâm (400, 400), khung 32×32 chạm đúng mép 416.
        assert_eq!(
            (cac_vat[1].x1, cac_vat[1].y1, cac_vat[1].x2, cac_vat[1].y2),
            (384.0, 384.0, 416.0, 416.0)
        );
        assert_eq!(cac_vat[1].class_id, 79);
    }

    #[test]
    fn diem_thap_bi_bo() {
        let mut output = ket_qua_rong();
        // 0.5 × 0.5 = 0.25 < 0.3
        dat_dong(&mut output, 10, [0.5, 0.5, 0.0, 0.0, 0.5], 3, 0.5);
        assert!(decode(&output, 1.0, NGUONG_DIEM).is_empty());
        // Hạ ngưỡng thì vật đó hiện ra; đúng bằng ngưỡng vẫn được giữ.
        assert_eq!(decode(&output, 1.0, 0.25).len(), 1);
    }

    #[test]
    fn chon_loai_diem_cao_nhat() {
        let mut output = ket_qua_rong();
        dat_dong(&mut output, 10, [0.5, 0.5, 0.0, 0.0, 1.0], 3, 0.6);
        output[10 * SO_COT + 5 + 41] = 0.9;
        let cac_vat = decode(&output, 1.0, NGUONG_DIEM);
        assert_eq!(cac_vat[0].class_id, 41);
        assert!(gan_bang(cac_vat[0].score, 0.9));
    }

    #[test]
    fn du_lieu_hong_khong_lam_vang() {
        // Sai độ dài.
        assert!(decode(&[1.0; 100], 1.0, NGUONG_DIEM).is_empty());
        // Tỉ lệ vô lý.
        let mut output = ket_qua_rong();
        dat_dong(&mut output, 10, [0.5, 0.5, 0.0, 0.0, 1.0], 3, 1.0);
        assert!(decode(&output, 0.0, NGUONG_DIEM).is_empty());
        assert!(decode(&output, f32::NAN, NGUONG_DIEM).is_empty());

        // Dòng có NaN hoặc kích thước vô cực bị bỏ, dòng tốt vẫn được giữ.
        dat_dong(&mut output, 11, [f32::NAN, 0.5, 0.0, 0.0, 1.0], 3, 1.0);
        dat_dong(&mut output, 12, [0.5, 0.5, 1000.0, 0.0, 1.0], 3, 1.0);
        dat_dong(&mut output, 13, [0.5, 0.5, 0.0, 0.0, f32::NAN], 3, 1.0);
        assert_eq!(decode(&output, 1.0, NGUONG_DIEM).len(), 1);
    }

    fn khung(x1: f32, y1: f32, x2: f32, y2: f32, score: f32, class_id: usize) -> Detection {
        Detection {
            x1,
            y1,
            x2,
            y2,
            score,
            class_id,
        }
    }

    #[test]
    fn iou_trung_khit() {
        let a = khung(10.0, 20.0, 110.0, 220.0, 0.9, 0);
        assert_eq!(iou(&a, &a.clone()), 1.0);
    }

    #[test]
    fn iou_khong_cham() {
        let a = khung(0.0, 0.0, 10.0, 10.0, 0.9, 0);
        let b = khung(20.0, 20.0, 30.0, 30.0, 0.9, 0);
        assert_eq!(iou(&a, &b), 0.0);
        // Chỉ chạm cạnh, không có diện tích chung.
        let ke = khung(10.0, 0.0, 20.0, 10.0, 0.9, 0);
        assert_eq!(iou(&a, &ke), 0.0);
    }

    #[test]
    fn iou_mot_nua() {
        // Hai khung 10×10 lệch nhau nửa chiều rộng: chung 50, hợp 150.
        let a = khung(0.0, 0.0, 10.0, 10.0, 0.9, 0);
        let b = khung(5.0, 0.0, 15.0, 10.0, 0.9, 0);
        assert!(gan_bang(iou(&a, &b), 1.0 / 3.0));
        assert!(gan_bang(iou(&b, &a), 1.0 / 3.0));
    }

    #[test]
    fn iou_khung_nam_trong_khung() {
        let lon = khung(0.0, 0.0, 10.0, 10.0, 0.9, 0);
        let nho = khung(0.0, 0.0, 5.0, 5.0, 0.9, 0);
        assert!(gan_bang(iou(&lon, &nho), 0.25));
    }

    #[test]
    fn iou_khung_khong_co_dien_tich() {
        let diem = khung(5.0, 5.0, 5.0, 5.0, 0.9, 0);
        assert_eq!(iou(&diem, &diem.clone()), 0.0);
        // Khung bị lộn ngược (x2 < x1) cũng coi như rỗng, không cho ra số âm.
        let nguoc = khung(10.0, 10.0, 0.0, 0.0, 0.9, 0);
        let thuong = khung(0.0, 0.0, 10.0, 10.0, 0.9, 0);
        assert_eq!(iou(&nguoc, &thuong), 0.0);
    }

    #[test]
    fn nms_giu_khung_diem_cao() {
        // Ba khung gần như trùng nhau quanh một vật; khung điểm cao nhất nằm giữa danh sách.
        let cac_khung = vec![
            khung(0.0, 0.0, 100.0, 100.0, 0.6, 0),
            khung(2.0, 2.0, 102.0, 102.0, 0.9, 0),
            khung(4.0, 0.0, 104.0, 100.0, 0.7, 0),
        ];
        let giu_lai = nms(cac_khung, NGUONG_IOU);
        assert_eq!(giu_lai.len(), 1);
        assert_eq!(giu_lai[0].score, 0.9);
        assert_eq!(giu_lai[0].x1, 2.0);
    }

    #[test]
    fn nms_khac_loai_khong_gop() {
        // Hai khung trùng khít nhưng khác loại (ví dụ người và ba lô): giữ cả hai.
        let cac_khung = vec![
            khung(0.0, 0.0, 100.0, 100.0, 0.9, 0),
            khung(0.0, 0.0, 100.0, 100.0, 0.8, 24),
        ];
        assert_eq!(nms(cac_khung, NGUONG_IOU).len(), 2);
    }

    #[test]
    fn nms_hai_vat_xa_nhau_giu_ca_hai() {
        let cac_khung = vec![
            khung(0.0, 0.0, 100.0, 100.0, 0.5, 0),
            khung(300.0, 0.0, 400.0, 100.0, 0.9, 0),
        ];
        let giu_lai = nms(cac_khung, NGUONG_IOU);
        // Kết quả xếp theo điểm giảm dần.
        assert_eq!(giu_lai.len(), 2);
        assert_eq!((giu_lai[0].score, giu_lai[1].score), (0.9, 0.5));
    }

    #[test]
    fn nms_khung_da_bi_bo_khong_loai_khung_khac() {
        // A chồng B, B chồng C, nhưng A không chồng C. B bị A loại,
        // và vì B đã bị loại nên C vẫn được giữ.
        let a = khung(0.0, 0.0, 100.0, 100.0, 0.9, 0);
        let b = khung(40.0, 0.0, 140.0, 100.0, 0.8, 0);
        let c = khung(80.0, 0.0, 180.0, 100.0, 0.7, 0);
        assert!(iou(&a, &b) < NGUONG_IOU); // 60/140 ≈ 0.43: chưa đủ để gộp
        let giu_lai = nms(vec![a.clone(), b.clone(), c.clone()], 0.4);
        let cac_diem: Vec<f32> = giu_lai.iter().map(|vat| vat.score).collect();
        assert_eq!(cac_diem, [0.9, 0.7]);

        // Với ngưỡng mặc định 0.45 thì không cặp nào đủ chồng nhau: giữ cả ba.
        assert_eq!(nms(vec![a, b, c], NGUONG_IOU).len(), 3);
    }

    #[test]
    fn nms_dung_nguong_thi_chua_gop() {
        // IoU đúng bằng 1/3; ngưỡng 1/3 thì chưa vượt nên giữ cả hai.
        let a = khung(0.0, 0.0, 10.0, 10.0, 0.9, 0);
        let b = khung(5.0, 0.0, 15.0, 10.0, 0.8, 0);
        let muc = iou(&a, &b);
        assert_eq!(nms(vec![a.clone(), b.clone()], muc).len(), 2);
        assert_eq!(nms(vec![a, b], muc - 0.01).len(), 1);
    }

    #[test]
    fn nms_danh_sach_rong() {
        assert!(nms(Vec::new(), NGUONG_IOU).is_empty());
    }
}
