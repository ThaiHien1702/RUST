use crate::track::Track;
use std::collections::HashMap;

/// Vật phải cách vạch xa hơn bấy nhiêu (toạ độ 0–1) mới được ghi nhận là "ở bên này".
/// Nhờ vậy vật rung rinh ngay trên vạch không bị đếm đi đếm lại.
pub const LE_MAC_DINH: f32 = 0.02;

/// Vạch đếm: đoạn thẳng từ `a` tới `b`, toạ độ 0–1 (gốc ở góc trên trái hình).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub a: (f32, f32),
    pub b: (f32, f32),
}

impl Line {
    /// Từ dạng lưu trong file cấu hình: `[ax, ay, bx, by]`.
    pub fn from_array(so: [f32; 4]) -> Line {
        Line {
            a: (so[0], so[1]),
            b: (so[2], so[3]),
        }
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.a.0, self.a.1, self.b.0, self.b.1]
    }

    pub fn length(&self) -> f32 {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        (dx * dx + dy * dy).sqrt()
    }

    /// Vạch cùng chỗ nhưng đổi hai đầu, tức là đổi chiều "Vào".
    pub fn reversed(self) -> Line {
        Line {
            a: self.b,
            b: self.a,
        }
    }

    /// Vectơ dài 1, vuông góc với vạch, chỉ về bên dương (chiều "Vào").
    pub fn in_direction(&self) -> (f32, f32) {
        let do_dai = self.length();
        if do_dai == 0.0 {
            return (0.0, 0.0);
        }
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        (dy / do_dai, -dx / do_dai)
    }

    /// Khoảng cách có dấu từ `p` tới đường thẳng chứa vạch.
    /// Dương = bên tay trái của người đi trên hình từ `a` tới `b`.
    /// Ví dụ vạch dọc, `a` ở trên, `b` ở dưới: nửa phải màn hình là dương.
    pub fn signed_distance(&self, p: (f32, f32)) -> f32 {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let do_dai = (dx * dx + dy * dy).sqrt();
        if do_dai == 0.0 {
            return 0.0; // Hai đầu trùng nhau: không có bên nào.
        }
        // Tích có hướng của (b - a) và (p - a), đổi dấu vì trục y của hình hướng xuống.
        (dy * (p.0 - self.a.0) - dx * (p.1 - self.a.1)) / do_dai
    }

    /// Hình chiếu của `p` lên đường thẳng có rơi vào giữa hai đầu vạch không.
    fn chieu_trong_doan(&self, p: (f32, f32)) -> bool {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let binh_phuong_do_dai = dx * dx + dy * dy;
        if binh_phuong_do_dai == 0.0 {
            return false;
        }
        let t = ((p.0 - self.a.0) * dx + (p.1 - self.a.1) * dy) / binh_phuong_do_dai;
        (0.0..=1.0).contains(&t)
    }
}

/// Chiều đi qua vạch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Từ bên âm sang bên dương.
    In,
    /// Từ bên dương sang bên âm.
    Out,
}

/// Bên của vạch mà một vật đang đứng.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ben {
    Am,
    Duong,
}

/// Đếm số vật đi qua vạch theo từng chiều.
pub struct LineCounter {
    pub in_count: u64,
    pub out_count: u64,
    line: Line,
    margin: f32,
    /// Bên được ghi nhận gần nhất của từng vật (theo `Track::id`).
    ben_cua_vat: HashMap<u64, Ben>,
}

impl LineCounter {
    pub fn new(line: Line, margin: f32) -> LineCounter {
        LineCounter {
            in_count: 0,
            out_count: 0,
            line,
            margin,
            ben_cua_vat: HashMap::new(),
        }
    }

    /// Đưa vào danh sách vật của hình mới. Trả về các lần qua vạch vừa xảy ra.
    pub fn update(&mut self, tracks: &[Track]) -> Vec<(u64, Direction)> {
        let mut vua_qua = Vec::new();

        for vat in tracks {
            let tam = (vat.cx, vat.cy);
            let khoang_cach = self.line.signed_distance(tam);
            // Còn trong lề quanh vạch: chưa kết luận, giữ bên đã ghi nhận trước đó.
            if khoang_cach.abs() <= self.margin {
                continue;
            }
            let ben = if khoang_cach > 0.0 {
                Ben::Duong
            } else {
                Ben::Am
            };

            // `insert` trả về giá trị cũ: `None` nghĩa là vật mới, chỉ ghi nhận chứ không đếm.
            let Some(ben_cu) = self.ben_cua_vat.insert(vat.id, ben) else {
                continue;
            };
            // Đổi bên nhưng vòng qua ngoài đầu vạch thì không tính.
            if ben_cu == ben || !self.line.chieu_trong_doan(tam) {
                continue;
            }

            let chieu = match ben {
                Ben::Duong => Direction::In,
                Ben::Am => Direction::Out,
            };
            match chieu {
                Direction::In => self.in_count += 1,
                Direction::Out => self.out_count += 1,
            }
            vua_qua.push((vat.id, chieu));
        }

        // Quên những vật không còn được theo dõi, để bảng không lớn dần mãi.
        self.ben_cua_vat
            .retain(|id, _| tracks.iter().any(|vat| vat.id == *id));

        vua_qua
    }

    /// Đưa hai số đếm về 0.
    pub fn reset(&mut self) {
        self.in_count = 0;
        self.out_count = 0;
    }

    /// Quên vị trí của mọi vật nhưng giữ số đếm. Dùng khi nguồn vật thay đổi
    /// (số định danh bắt đầu lại, không còn chỉ cùng một vật như trước).
    pub fn forget_tracks(&mut self) {
        self.ben_cua_vat.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quen_vat_thi_giu_so_dem_va_khong_dem_nham() {
        let vat = |id, cx| Track {
            id,
            cx,
            cy: 0.5,
            missed: 0,
        };
        let vach = Line {
            a: (0.5, 0.1),
            b: (0.5, 0.9),
        };
        let mut bo_dem = LineCounter::new(vach, LE_MAC_DINH);
        bo_dem.update(&[vat(1, 0.3)]);
        assert_eq!(bo_dem.update(&[vat(1, 0.7)]).len(), 1);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 0));

        // Vật số 1 của nguồn mới là một vật khác: nó hiện ra ở bên kia vạch thì không đếm.
        bo_dem.forget_tracks();
        assert!(bo_dem.update(&[vat(1, 0.3)]).is_empty());
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 0));
        // Nhưng từ đó nó đi qua vạch thì vẫn đếm bình thường.
        assert_eq!(bo_dem.update(&[vat(1, 0.7)]).len(), 1);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (2, 0));
    }

    /// Vạch dọc giữa hình, `a` ở trên: bên trái màn hình là âm, bên phải là dương.
    fn vach_doc() -> Line {
        Line {
            a: (0.5, 0.2),
            b: (0.5, 0.8),
        }
    }

    fn bo_dem() -> LineCounter {
        LineCounter::new(vach_doc(), LE_MAC_DINH)
    }

    fn vat(id: u64, cx: f32, cy: f32) -> Track {
        Track {
            id,
            cx,
            cy,
            missed: 0,
        }
    }

    /// Cho một vật đi lần lượt qua các điểm; gom mọi lần qua vạch.
    fn di(bo_dem: &mut LineCounter, id: u64, cac_diem: &[(f32, f32)]) -> Vec<Direction> {
        let mut ket_qua = Vec::new();
        for &(x, y) in cac_diem {
            let vua_qua = bo_dem.update(&[vat(id, x, y)]);
            ket_qua.extend(vua_qua.into_iter().map(|(_, chieu)| chieu));
        }
        ket_qua
    }

    #[test]
    fn khoang_cach_co_dau() {
        let vach = vach_doc();
        assert!((vach.signed_distance((0.7, 0.5)) - 0.2).abs() < 1e-6);
        assert!((vach.signed_distance((0.2, 0.5)) + 0.3).abs() < 1e-6);
        assert_eq!(vach.signed_distance((0.5, 0.5)), 0.0);
        // Ngoài hai đầu vạch vẫn tính theo đường thẳng kéo dài.
        assert!((vach.signed_distance((0.6, 0.95)) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn mang_so_va_vach_doi_qua_lai() {
        let vach = Line::from_array([0.1, 0.2, 0.3, 0.4]);
        assert_eq!((vach.a, vach.b), ((0.1, 0.2), (0.3, 0.4)));
        assert_eq!(vach.to_array(), [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(vach.reversed().to_array(), [0.3, 0.4, 0.1, 0.2]);
    }

    #[test]
    fn huong_vao_chi_ve_ben_duong() {
        let vach = vach_doc();
        assert!((vach.length() - 0.6).abs() < 1e-6);
        let (nx, ny) = vach.in_direction();
        assert!((nx - 1.0).abs() < 1e-6 && ny.abs() < 1e-6);

        // Đi từ giữa vạch theo hướng đó thì tới bên dương, với mọi kiểu vạch.
        for so in [
            [0.2, 0.5, 0.8, 0.5],
            [0.1, 0.9, 0.7, 0.2],
            [0.9, 0.1, 0.3, 0.6],
        ] {
            let vach = Line::from_array(so);
            let (nx, ny) = vach.in_direction();
            let giua = ((vach.a.0 + vach.b.0) / 2.0, (vach.a.1 + vach.b.1) / 2.0);
            let d = vach.signed_distance((giua.0 + nx * 0.1, giua.1 + ny * 0.1));
            assert!((d - 0.1).abs() < 1e-5);
            assert!(
                vach.reversed()
                    .signed_distance((giua.0 + nx * 0.1, giua.1 + ny * 0.1))
                    < 0.0
            );
        }
    }

    #[test]
    fn dao_dau_vach_thi_dao_dau() {
        let nguoc = Line {
            a: (0.5, 0.8),
            b: (0.5, 0.2),
        };
        assert!(nguoc.signed_distance((0.7, 0.5)) < 0.0);
    }

    #[test]
    fn vach_ngang_va_vach_cheo() {
        // Vạch ngang đi từ trái sang phải: phía trên màn hình là bên tay trái → dương.
        let ngang = Line {
            a: (0.2, 0.5),
            b: (0.8, 0.5),
        };
        assert!((ngang.signed_distance((0.5, 0.3)) - 0.2).abs() < 1e-6);
        assert!(ngang.signed_distance((0.5, 0.9)) < 0.0);

        // Vạch chéo dài 1.0 đơn vị theo cạnh 0.6–0.8: khoảng cách là khoảng cách thật.
        let cheo = Line {
            a: (0.0, 0.0),
            b: (0.6, 0.8),
        };
        assert!((cheo.signed_distance((0.8, 0.0)).abs() - 0.64).abs() < 1e-6);
    }

    #[test]
    fn qua_vach_mot_chieu() {
        let mut bo_dem = bo_dem();
        let ket_qua = di(
            &mut bo_dem,
            1,
            &[(0.3, 0.5), (0.4, 0.5), (0.6, 0.5), (0.7, 0.5)],
        );
        assert_eq!(ket_qua, [Direction::In]);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 0));
    }

    #[test]
    fn qua_nguoc_lai() {
        let mut bo_dem = bo_dem();
        let ket_qua = di(&mut bo_dem, 1, &[(0.7, 0.5), (0.3, 0.5)]);
        assert_eq!(ket_qua, [Direction::Out]);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (0, 1));
    }

    #[test]
    fn rung_quanh_vach_khong_dem_lap() {
        let mut bo_dem = bo_dem();
        // Vào từ bên trái, rung 20 hình ngay trên vạch (trong lề 0.02), rồi đi hẳn sang phải.
        assert!(di(&mut bo_dem, 1, &[(0.3, 0.5)]).is_empty());
        for buoc in 0..20 {
            let x = if buoc % 2 == 0 { 0.49 } else { 0.51 };
            assert!(di(&mut bo_dem, 1, &[(x, 0.5)]).is_empty());
        }
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (0, 0));

        assert_eq!(di(&mut bo_dem, 1, &[(0.6, 0.5)]), [Direction::In]);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 0));
    }

    #[test]
    fn dung_bang_le_chua_tinh() {
        let mut bo_dem = LineCounter::new(vach_doc(), 0.25);
        // Cách vạch đúng 0.25 = lề: chưa ghi nhận bên nào, nên bước sau cũng chưa đếm.
        assert!(di(&mut bo_dem, 1, &[(0.25, 0.5), (0.9, 0.5)]).is_empty());
        assert_eq!(di(&mut bo_dem, 1, &[(0.1, 0.5)]), [Direction::Out]);
    }

    #[test]
    fn qua_roi_quay_lai() {
        let mut bo_dem = bo_dem();
        let ket_qua = di(&mut bo_dem, 1, &[(0.3, 0.5), (0.7, 0.5), (0.3, 0.5)]);
        assert_eq!(ket_qua, [Direction::In, Direction::Out]);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 1));
    }

    #[test]
    fn di_vong_qua_dau_vach() {
        let mut bo_dem = bo_dem();
        // Đổi bên ở y = 0.95, bên dưới đầu `b` (y = 0.8) của vạch.
        let ket_qua = di(&mut bo_dem, 1, &[(0.3, 0.95), (0.7, 0.95)]);
        assert!(ket_qua.is_empty());
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (0, 0));

        // Sau đó quay lại, lần này cắt ngang giữa vạch: đếm bình thường.
        assert_eq!(
            di(&mut bo_dem, 1, &[(0.7, 0.5), (0.3, 0.5)]),
            [Direction::Out]
        );
    }

    #[test]
    fn vat_moi_xuat_hien_khong_dem() {
        let mut bo_dem = bo_dem();
        // Vật 1 ở bên trái; vật 2 hiện ra lần đầu ở bên phải. Không ai qua vạch cả.
        assert!(bo_dem.update(&[vat(1, 0.3, 0.5)]).is_empty());
        assert!(
            bo_dem
                .update(&[vat(1, 0.3, 0.5), vat(2, 0.7, 0.5)])
                .is_empty()
        );
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (0, 0));
    }

    #[test]
    fn hai_vat_dem_rieng() {
        let mut bo_dem = bo_dem();
        bo_dem.update(&[vat(1, 0.3, 0.4), vat(2, 0.7, 0.6)]);
        let vua_qua = bo_dem.update(&[vat(1, 0.7, 0.4), vat(2, 0.3, 0.6)]);
        assert_eq!(vua_qua, [(1, Direction::In), (2, Direction::Out)]);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 1));
    }

    #[test]
    fn quen_vat_da_mat() {
        let mut bo_dem = bo_dem();
        bo_dem.update(&[vat(1, 0.3, 0.5)]);
        bo_dem.update(&[]); // Vật 1 không còn được theo dõi.
        // Số 1 hiện lại ở bên kia: coi như vật mới, không đếm.
        assert!(bo_dem.update(&[vat(1, 0.7, 0.5)]).is_empty());
        assert_eq!(bo_dem.ben_cua_vat.len(), 1);
    }

    #[test]
    fn vach_hai_dau_trung_nhau_khong_dem() {
        let diem = Line {
            a: (0.5, 0.5),
            b: (0.5, 0.5),
        };
        let mut bo_dem = LineCounter::new(diem, LE_MAC_DINH);
        assert!(di(&mut bo_dem, 1, &[(0.1, 0.5), (0.9, 0.5), (0.1, 0.5)]).is_empty());
    }

    #[test]
    fn reset_ve_0() {
        let mut bo_dem = bo_dem();
        di(&mut bo_dem, 1, &[(0.3, 0.5), (0.7, 0.5), (0.3, 0.5)]);
        bo_dem.reset();
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (0, 0));

        // Vị trí của vật vẫn được nhớ: lần qua kế tiếp được đếm từ 0.
        assert_eq!(di(&mut bo_dem, 1, &[(0.7, 0.5)]), [Direction::In]);
        assert_eq!((bo_dem.in_count, bo_dem.out_count), (1, 0));
    }
}
