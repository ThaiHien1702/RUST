use std::time::{Duration, Instant};

/// Giữ khoảng nghỉ tối thiểu giữa hai lần tự chụp.
pub struct Cooldown {
    period: Duration,
    lan_cuoi: Option<Instant>,
}

impl Cooldown {
    pub fn new(period: Duration) -> Cooldown {
        Cooldown {
            period,
            lan_cuoi: None,
        }
    }

    pub fn set_period(&mut self, period: Duration) {
        self.period = period;
    }

    /// Trả về `true` nếu đã qua khoảng nghỉ, và ghi nhớ `now` là lần chụp mới nhất.
    pub fn ready(&mut self, now: Instant) -> bool {
        let san_sang = match self.lan_cuoi {
            None => true,
            Some(lan_cuoi) => now.duration_since(lan_cuoi) >= self.period,
        };
        if san_sang {
            self.lan_cuoi = Some(now);
        }
        san_sang
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_dau_san_sang() {
        let mut nghi = Cooldown::new(Duration::from_secs(5));
        assert!(nghi.ready(Instant::now()));
    }

    #[test]
    fn trong_5_giay_chua_san_sang() {
        let mut nghi = Cooldown::new(Duration::from_secs(5));
        let bat_dau = Instant::now();
        assert!(nghi.ready(bat_dau));
        assert!(!nghi.ready(bat_dau + Duration::from_millis(4900)));
    }

    #[test]
    fn sau_5_giay_san_sang() {
        let mut nghi = Cooldown::new(Duration::from_secs(5));
        let bat_dau = Instant::now();
        assert!(nghi.ready(bat_dau));
        assert!(nghi.ready(bat_dau + Duration::from_secs(5)));
    }

    #[test]
    fn lan_bi_tu_choi_khong_keo_dai_thoi_gian_nghi() {
        let mut nghi = Cooldown::new(Duration::from_secs(5));
        let bat_dau = Instant::now();
        assert!(nghi.ready(bat_dau));
        assert!(!nghi.ready(bat_dau + Duration::from_secs(3)));
        assert!(nghi.ready(bat_dau + Duration::from_secs(5)));
    }
}
