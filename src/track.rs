/// Hai hình liên tiếp, một vật không đi xa hơn bấy nhiêu (toạ độ 0–1) thì vẫn là nó.
pub const KHOANG_CACH_LON_NHAT: f32 = 0.12;
/// Khi tâm vật lấy từ AI: AI chạy ít hình mỗi giây hơn nên vật kịp đi xa hơn giữa hai lần.
pub const KHOANG_CACH_LON_NHAT_AI: f32 = 0.2;
/// Vật không thấy quá bấy nhiêu hình liên tiếp thì bị quên.
pub const SO_HINH_MAT_DAU: u32 = 5;

/// Một vật đang được theo dõi qua nhiều hình.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Số định danh, tăng dần và không bao giờ dùng lại.
    pub id: u64,
    /// Vị trí tâm gần nhất nhìn thấy (toạ độ 0–1).
    pub cx: f32,
    pub cy: f32,
    /// Số hình liên tiếp gần đây không thấy vật này. 0 = vừa thấy ở hình mới nhất.
    pub missed: u32,
}

/// Gắn số định danh cho các điểm qua từng hình, dựa vào việc vật ở gần chỗ cũ.
pub struct Tracker {
    max_dist: f32,
    max_missed: u32,
    cac_vat: Vec<Track>,
    id_ke_tiep: u64,
}

impl Tracker {
    pub fn new(max_dist: f32, max_missed: u32) -> Tracker {
        Tracker {
            max_dist,
            max_missed,
            cac_vat: Vec::new(),
            id_ke_tiep: 1,
        }
    }

    /// Đưa vào tâm các vật của hình mới. Trả về mọi vật đang theo dõi,
    /// kể cả vật tạm mất dấu (`missed > 0`).
    pub fn update(&mut self, points: &[(f32, f32)]) -> &[Track] {
        // Mọi cặp (vật cũ, điểm mới) đủ gần, xếp từ gần tới xa.
        let mut cac_cap = Vec::new();
        for (i_vat, vat) in self.cac_vat.iter().enumerate() {
            for (i_diem, &(x, y)) in points.iter().enumerate() {
                let khoang_cach = ((vat.cx - x).powi(2) + (vat.cy - y).powi(2)).sqrt();
                if khoang_cach <= self.max_dist {
                    cac_cap.push((khoang_cach, i_vat, i_diem));
                }
            }
        }
        cac_cap.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Lấy lần lượt cặp gần nhất mà cả vật lẫn điểm đều chưa có đôi.
        let mut vat_da_ghep = vec![false; self.cac_vat.len()];
        let mut diem_da_ghep = vec![false; points.len()];
        for (_, i_vat, i_diem) in cac_cap {
            if vat_da_ghep[i_vat] || diem_da_ghep[i_diem] {
                continue;
            }
            vat_da_ghep[i_vat] = true;
            diem_da_ghep[i_diem] = true;

            let vat = &mut self.cac_vat[i_vat];
            (vat.cx, vat.cy) = points[i_diem];
            vat.missed = 0;
        }

        // Vật không có điểm nào nhận: tính thêm một hình mất dấu.
        for (vat, da_ghep) in self.cac_vat.iter_mut().zip(&vat_da_ghep) {
            if !da_ghep {
                vat.missed += 1;
            }
        }
        let max_missed = self.max_missed;
        self.cac_vat.retain(|vat| vat.missed <= max_missed);

        // Điểm không thuộc vật cũ nào: vật mới.
        for (&(cx, cy), da_ghep) in points.iter().zip(&diem_da_ghep) {
            if !da_ghep {
                self.cac_vat.push(Track {
                    id: self.id_ke_tiep,
                    cx,
                    cy,
                    missed: 0,
                });
                self.id_ke_tiep += 1;
            }
        }

        &self.cac_vat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn may_theo_doi() -> Tracker {
        Tracker::new(KHOANG_CACH_LON_NHAT, SO_HINH_MAT_DAU)
    }

    fn cac_id(cac_vat: &[Track]) -> Vec<u64> {
        cac_vat.iter().map(|vat| vat.id).collect()
    }

    #[test]
    fn mot_vat_giu_id() {
        let mut may = may_theo_doi();
        for buoc in 0..10 {
            let x = 0.1 + 0.02 * buoc as f32;
            let cac_vat = may.update(&[(x, 0.5)]);
            assert_eq!(cac_id(cac_vat), [1]);
            assert_eq!((cac_vat[0].cx, cac_vat[0].cy), (x, 0.5));
            assert_eq!(cac_vat[0].missed, 0);
        }
    }

    #[test]
    fn hai_vat_khong_lan_id() {
        let mut may = may_theo_doi();
        // Hai vật đi song song sang phải, cách nhau 0.1 theo chiều dọc.
        for buoc in 0..10 {
            let x = 0.1 + 0.03 * buoc as f32;
            // Đổi thứ tự điểm ở mỗi hình: kết quả không được phụ thuộc thứ tự đưa vào.
            let diem = if buoc % 2 == 0 {
                [(x, 0.4), (x, 0.5)]
            } else {
                [(x, 0.5), (x, 0.4)]
            };
            let cac_vat = may.update(&diem);

            assert_eq!(cac_vat.len(), 2);
            let vat_tren = cac_vat.iter().find(|vat| vat.cy == 0.4).unwrap();
            let vat_duoi = cac_vat.iter().find(|vat| vat.cy == 0.5).unwrap();
            assert_eq!((vat_tren.id, vat_duoi.id), (1, 2));
        }
    }

    #[test]
    fn nhay_xa_thanh_vat_moi() {
        let mut may = may_theo_doi();
        may.update(&[(0.2, 0.5)]);
        let cac_vat = may.update(&[(0.7, 0.5)]);

        // Vật cũ còn đó (mất dấu 1 hình), điểm ở xa là vật mới.
        assert_eq!(cac_id(cac_vat), [1, 2]);
        assert_eq!(cac_vat[0].missed, 1);
        assert_eq!((cac_vat[0].cx, cac_vat[0].cy), (0.2, 0.5));
        assert_eq!(cac_vat[1].missed, 0);
    }

    #[test]
    fn dung_nguong_khoang_cach_van_ghep() {
        let mut may = Tracker::new(0.25, SO_HINH_MAT_DAU);
        may.update(&[(0.25, 0.5)]);
        assert_eq!(cac_id(may.update(&[(0.5, 0.5)])), [1]);
    }

    #[test]
    fn mat_dau_5_hinh_van_giu() {
        let mut may = may_theo_doi();
        may.update(&[(0.5, 0.5)]);
        for _ in 0..5 {
            may.update(&[]);
        }
        // Thấy lại ở gần chỗ cũ: vẫn là vật số 1.
        let cac_vat = may.update(&[(0.52, 0.5)]);
        assert_eq!(cac_id(cac_vat), [1]);
        assert_eq!(cac_vat[0].missed, 0);
    }

    #[test]
    fn mat_dau_6_hinh_thi_bo() {
        let mut may = may_theo_doi();
        may.update(&[(0.5, 0.5)]);
        for _ in 0..5 {
            assert_eq!(may.update(&[]).len(), 1);
        }
        assert!(may.update(&[]).is_empty());

        // Xuất hiện lại đúng chỗ cũ cũng là vật mới.
        assert_eq!(cac_id(may.update(&[(0.5, 0.5)])), [2]);
    }

    #[test]
    fn id_khong_dung_lai() {
        let mut may = may_theo_doi();
        let mut da_thay = Vec::new();
        for _ in 0..3 {
            da_thay.extend(cac_id(may.update(&[(0.5, 0.5)])));
            for _ in 0..6 {
                may.update(&[]);
            }
        }
        assert_eq!(da_thay, [1, 2, 3]);
    }

    #[test]
    fn moi_diem_chi_thuoc_mot_vat() {
        let mut may = may_theo_doi();
        may.update(&[(0.40, 0.5), (0.50, 0.5)]);
        // Chỉ còn một điểm, gần vật 2 hơn: vật 2 nhận, vật 1 mất dấu.
        let cac_vat = may.update(&[(0.48, 0.5)]);
        assert_eq!(cac_id(cac_vat), [1, 2]);
        assert_eq!(cac_vat[0].missed, 1);
        assert_eq!(cac_vat[1].missed, 0);
        assert_eq!(cac_vat[1].cx, 0.48);
    }

    #[test]
    fn ghep_cap_gan_nhat_truoc() {
        let mut may = may_theo_doi();
        may.update(&[(0.30, 0.5), (0.40, 0.5)]);
        // Cả hai cùng dịch sang phải 0.06. Điểm 0.36 gần vật 2 (0.04) hơn vật 1 (0.06):
        // ghép gần nhất trước sẽ đưa nó cho vật 2, vật 1 hết điểm trong tầm với 0.46 xa 0.16.
        let cac_vat = may.update(&[(0.36, 0.5), (0.46, 0.5)]);
        let vat_2 = cac_vat.iter().find(|vat| vat.id == 2).unwrap();
        assert_eq!(vat_2.cx, 0.36);
        // Điểm còn lại thành vật mới chứ không bị gán bừa.
        assert_eq!(cac_id(cac_vat), [1, 2, 3]);
    }
}
