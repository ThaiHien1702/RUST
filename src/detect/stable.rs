use std::time::{Duration, Instant};

/// Số đếm phải giữ nguyên bấy lâu thì mới được nhận.
pub const GIU_MAC_DINH: Duration = Duration::from_secs(1);

/// Làm cho số đếm bớt nhấp nháy.
///
/// Mô hình AI đôi khi sót một vật ở một hình rồi thấy lại ở hình sau, nên số thô
/// có thể nhảy 3 → 2 → 3 trong chớp mắt. `StableCount` chỉ nhận một số mới khi số
/// đó đã giữ nguyên đủ lâu.
pub struct StableCount {
    giu: Duration,
    /// Số đã được nhận; `None` khi chưa có số nào giữ đủ lâu.
    on_dinh: Option<usize>,
    /// Số thô đang chờ, và lúc nó bắt đầu xuất hiện liên tục.
    ung_vien: Option<(usize, Instant)>,
}

impl StableCount {
    pub fn new(hold: Duration) -> Self {
        StableCount {
            giu: hold,
            on_dinh: None,
            ung_vien: None,
        }
    }

    /// Đưa vào số thô của hình mới nhất.
    /// Trả `Some(n)` đúng một lần, vào lúc `n` trở thành số ổn định mới.
    pub fn update(&mut self, raw: usize, now: Instant) -> Option<usize> {
        let tu_luc = match self.ung_vien {
            Some((so, tu_luc)) if so == raw => tu_luc,
            _ => {
                // Số thô vừa đổi: bắt đầu đếm thời gian lại từ đầu.
                self.ung_vien = Some((raw, now));
                now
            }
        };
        let du_lau = now.saturating_duration_since(tu_luc) >= self.giu;
        if du_lau && self.on_dinh != Some(raw) {
            self.on_dinh = Some(raw);
            return Some(raw);
        }
        None
    }

    /// Số ổn định hiện tại; `None` khi chưa có.
    pub fn value(&self) -> Option<usize> {
        self.on_dinh
    }

    /// Quên hết, dùng khi đổi loại vật hoặc mất hình.
    pub fn reset(&mut self) {
        self.on_dinh = None;
        self.ung_vien = None;
    }
}

impl Default for StableCount {
    fn default() -> Self {
        StableCount::new(GIU_MAC_DINH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Bộ đếm đã có sẵn số ổn định `so`, kèm thời điểm ngay sau đó.
    fn da_on_dinh(so: usize) -> (StableCount, Instant) {
        let t0 = Instant::now();
        let mut dem = StableCount::new(ms(1000));
        assert_eq!(dem.update(so, t0), None);
        assert_eq!(dem.update(so, t0 + ms(1000)), Some(so));
        (dem, t0 + ms(1000))
    }

    #[test]
    fn nhap_nhay_3_2_3_khong_doi() {
        let (mut dem, t) = da_on_dinh(3);
        // Cứ 100 ms số thô lại đổi giữa 2 và 3, suốt 5 giây.
        for buoc in 1..=50u64 {
            let raw = if buoc % 2 == 1 { 2 } else { 3 };
            assert_eq!(dem.update(raw, t + ms(buoc * 100)), None, "bước {buoc}");
        }
        assert_eq!(dem.value(), Some(3));
    }

    #[test]
    fn giu_1_giay_thi_doi() {
        let (mut dem, t) = da_on_dinh(3);
        assert_eq!(dem.update(2, t + ms(100)), None);
        assert_eq!(dem.update(2, t + ms(600)), None);
        assert_eq!(dem.update(2, t + ms(1099)), None, "chưa đủ 1 giây");
        assert_eq!(dem.update(2, t + ms(1100)), Some(2));
        assert_eq!(dem.value(), Some(2));
    }

    #[test]
    fn khong_bao_lap_lai() {
        let (mut dem, t) = da_on_dinh(3);
        for buoc in 1..=30u64 {
            assert_eq!(dem.update(3, t + ms(buoc * 100)), None);
        }
        assert_eq!(dem.value(), Some(3));
    }

    #[test]
    fn so_dau_tien_cung_phai_giu_du_lau() {
        let t0 = Instant::now();
        let mut dem = StableCount::new(ms(1000));
        assert_eq!(dem.value(), None);
        assert_eq!(dem.update(0, t0), None);
        assert_eq!(dem.update(0, t0 + ms(500)), None);
        assert_eq!(dem.value(), None);
        assert_eq!(dem.update(0, t0 + ms(1000)), Some(0));
    }

    #[test]
    fn bi_ngat_giua_chung_thi_tinh_lai_tu_dau() {
        let (mut dem, t) = da_on_dinh(3);
        assert_eq!(dem.update(2, t + ms(100)), None);
        assert_eq!(dem.update(3, t + ms(900)), None);
        // Số 2 quay lại ở 1000 ms: phải giữ tới 2000 ms chứ không phải 1100 ms.
        assert_eq!(dem.update(2, t + ms(1000)), None);
        assert_eq!(dem.update(2, t + ms(1900)), None);
        assert_eq!(dem.update(2, t + ms(2000)), Some(2));
    }

    #[test]
    fn dat_lai_thi_quen_het() {
        let (mut dem, t) = da_on_dinh(3);
        dem.reset();
        assert_eq!(dem.value(), None);
        assert_eq!(dem.update(3, t + ms(100)), None);
        assert_eq!(dem.update(3, t + ms(1100)), Some(3));
    }

    #[test]
    fn dong_ho_lui_khong_lam_hong() {
        let (mut dem, t) = da_on_dinh(3);
        assert_eq!(dem.update(2, t + ms(500)), None);
        assert_eq!(dem.update(2, t), None);
        assert_eq!(dem.value(), Some(3));
    }

    #[test]
    fn mac_dinh_giu_1_giay() {
        assert_eq!(GIU_MAC_DINH, Duration::from_secs(1));
        let t0 = Instant::now();
        let mut dem = StableCount::default();
        assert_eq!(dem.update(4, t0), None);
        assert_eq!(dem.update(4, t0 + ms(999)), None);
        assert_eq!(dem.update(4, t0 + ms(1000)), Some(4));
    }
}
