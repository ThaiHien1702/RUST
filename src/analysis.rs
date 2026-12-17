use crate::blob::{self, Blob};
use crate::capture::{self, DaChup, NoiLuu};
use crate::cooldown::Cooldown;
use crate::detect::decode::{self, Detection};
use crate::detect::stable::StableCount;
use crate::detect::{Detector, coco};
use crate::eventlog;
use crate::frame::Frame;
use crate::line::{self, Direction, Line, LineCounter};
use crate::motion::{MASK_H, MASK_W, MotionDetector};
use crate::storage::{CaptureKind, LimitOutcome};
use crate::track::{self, Track, Tracker};
use eframe::egui;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

/// Kết quả AI cũ hơn mức này thì không còn được coi là "đang có".
pub const AI_CU_SAU: Duration = Duration::from_secs(2);
/// Dù số không đổi, cứ bấy lâu lại ghi một dòng vào file số đếm.
const GHI_SO_DEM_MOI: Duration = Duration::from_secs(60);

/// Lệnh từ giao diện gửi xuống luồng phân tích.
pub enum Command {
    SetSensitivity(f32),
    SetAutoCapture(bool),
    SetCooldown(Duration),
    /// Chụp ngay hình hiện tại (người dùng bấm nút).
    CaptureNow,
    /// Bật/tắt việc gửi mặt nạ chuyển động và các cụm về giao diện.
    SetShowMask(bool),
    /// Đặt vạch đếm mới (hoặc bỏ vạch). Số đếm về 0.
    SetLine(Option<Line>),
    /// Đưa số đếm về 0, giữ nguyên vạch.
    ResetCount,
    /// Đếm tiếp từ các số có sẵn (dùng khi kết nối lại).
    RestoreCount {
        vao: u64,
        ra: u64,
    },
    /// Bật/tắt chụp ảnh khi có vật qua vạch.
    SetCaptureOnCross(bool),
    /// Giao bộ tìm vật (mô hình AI) cho luồng phân tích.
    SetDetector(Box<dyn Detector>),
    /// Bật/tắt việc chạy mô hình AI.
    SetAiEnabled(bool),
    /// Chọn loại vật cần đếm (số thứ tự trong 80 loại của COCO).
    SetCountClass(usize),
    /// Bật/tắt chụp ảnh khi số vật AI đếm được thay đổi.
    SetCaptureOnCount(bool),
    /// Đếm qua vạch theo vật AI nhìn thấy (true) hay theo cụm chuyển động (false).
    SetLineByAi(bool),
}

/// Kết quả luồng phân tích gửi về giao diện.
pub enum Event {
    Motion {
        moving: bool,
        ratio: f32,
    },
    Captured {
        kind: CaptureKind,
        result: Result<DaChup, String>,
    },
    /// Mặt nạ chuyển động của hình vừa xử lý (`MASK_W * MASK_H` ô).
    Mask(Vec<bool>),
    /// Các cụm chuyển động tìm được trên mặt nạ đó.
    Blobs(Vec<Blob>),
    /// Các vật đang được theo dõi, kèm số định danh.
    Tracks(Vec<Track>),
    /// Số vật đã qua vạch theo từng chiều, gửi mỗi khi có thay đổi.
    Count {
        vao: u64,
        ra: u64,
    },
    /// Không ghi được một lần qua vạch vào file CSV (số đếm vẫn đúng).
    CrossingLogFailed(String),
    /// Các vật mô hình AI vừa tìm thấy, toạ độ theo điểm ảnh của hình `rong`×`cao`.
    Objects {
        cac_vat: Vec<Detection>,
        rong: u32,
        cao: u32,
        /// Mô hình chạy mất bao nhiêu mili giây cho hình này.
        mat_ms: f32,
        /// Loại vật đang được đếm lúc có kết quả này.
        loai: usize,
        /// Số vật loại đó sau khi lọc nhấp nháy; `None` = chưa giữ nguyên đủ lâu.
        on_dinh: Option<usize>,
    },
    /// Mô hình AI gặp lỗi và đã dừng.
    AiFailed(String),
    /// Không ghi được số đếm vào file CSV (số trên màn hình vẫn đúng).
    CountLogFailed(String),
}

/// Kết quả một lần chạy mô hình, do luồng AI gửi về luồng phân tích.
struct KetQuaAi {
    cac_vat: Vec<Detection>,
    rong: u32,
    cao: u32,
    mat_ms: f32,
}

/// Giữ số đếm ổn định của loại đang chọn và quyết định lúc nào ghi file, lúc nào chụp.
struct DemAi {
    loai: usize,
    on_dinh: StableCount,
    /// Lúc nhận kết quả AI gần nhất.
    ket_qua_cuoi: Option<Instant>,
    /// Lúc ghi file số đếm gần nhất.
    ghi_cuoi: Option<Instant>,
}

/// Điều rút ra được từ một kết quả AI.
#[derive(Debug, PartialEq)]
struct BuocDem {
    on_dinh: Option<usize>,
    /// Số ổn định vừa đổi từ một số khác (không tính lần đầu có số).
    vua_doi: bool,
    /// Số cần ghi vào file ngay bây giờ, nếu có.
    can_ghi: Option<usize>,
}

impl DemAi {
    fn new() -> DemAi {
        DemAi {
            loai: 0,
            on_dinh: StableCount::default(),
            ket_qua_cuoi: None,
            ghi_cuoi: None,
        }
    }

    /// Đổi loại vật: số của loại cũ không nói gì về loại mới.
    fn dat_loai(&mut self, loai: usize) {
        self.loai = loai;
        self.quen();
    }

    fn quen(&mut self) {
        self.on_dinh.reset();
        self.ket_qua_cuoi = None;
    }

    /// AI đã ngừng một lúc (mất hình, bị tắt) trước thời điểm `now`.
    fn bi_ngat(&self, now: Instant) -> bool {
        self.ket_qua_cuoi
            .is_some_and(|luc| now.saturating_duration_since(luc) > AI_CU_SAU)
    }

    fn nhan(&mut self, cac_vat: &[Detection], now: Instant) -> BuocDem {
        // AI ngừng một lúc thì số cũ không còn đáng tin: tính lại từ đầu.
        if self.bi_ngat(now) {
            self.on_dinh.reset();
        }
        self.ket_qua_cuoi = Some(now);

        let truoc = self.on_dinh.value();
        let so_tho = decode::count_class(cac_vat, self.loai);
        let moi = self.on_dinh.update(so_tho, now);
        let on_dinh = self.on_dinh.value();

        // Ghi khi số đổi, và ghi nhắc lại định kỳ để file cho thấy ứng dụng vẫn chạy.
        let den_han = self
            .ghi_cuoi
            .is_none_or(|luc| now.saturating_duration_since(luc) >= GHI_SO_DEM_MOI);
        let can_ghi = on_dinh.filter(|_| moi.is_some() || den_han);
        if can_ghi.is_some() {
            self.ghi_cuoi = Some(now);
        }

        BuocDem {
            on_dinh,
            vua_doi: moi.is_some() && truoc.is_some(),
            can_ghi,
        }
    }
}

/// Đường liên lạc với luồng chạy mô hình AI.
struct LuongAi {
    gui_hinh: SyncSender<Arc<Frame>>,
    ket_qua: Receiver<Result<KetQuaAi, String>>,
}

/// Chạy mô hình ở một luồng riêng, vì mỗi hình mất hàng chục mili giây:
/// làm chung luồng thì việc dò chuyển động và đếm qua vạch sẽ chậm theo.
fn chay_luong_ai(mut may_do_vat: Box<dyn Detector>) -> LuongAi {
    // Hàng chờ 1 hình: mô hình đang bận thì hình mới bị bỏ, không dồn lại.
    let (gui_hinh, nhan_hinh) = sync_channel::<Arc<Frame>>(1);
    let (gui_ket_qua, ket_qua) = channel();

    std::thread::spawn(move || {
        while let Ok(hinh) = nhan_hinh.recv() {
            let bat_dau = Instant::now();
            let ket_qua = may_do_vat
                .detect(&hinh)
                .map(|cac_vat| KetQuaAi {
                    cac_vat,
                    rong: hinh.width,
                    cao: hinh.height,
                    mat_ms: bat_dau.elapsed().as_secs_f32() * 1000.0,
                })
                .map_err(|loi| loi.to_string());

            // Gặp lỗi thì báo một lần rồi dừng, không báo lại ở mọi hình.
            let co_loi = ket_qua.is_err();
            if gui_ket_qua.send(ket_qua).is_err() || co_loi {
                return;
            }
        }
    });

    LuongAi { gui_hinh, ket_qua }
}

/// Giao diện đã đóng nên không còn ai nhận sự kiện: luồng phân tích nên dừng.
struct GiaoDienDong;

/// Cho bộ đếm xem vị trí mới của các vật và ghi từng lần qua vạch vào file CSV.
/// Trả về `true` nếu có vật vừa qua vạch.
fn dem_qua_vach(
    bo_dem: &mut LineCounter,
    cac_vat: &[Track],
    noi_luu: &NoiLuu,
    events: &Sender<Event>,
) -> Result<bool, GiaoDienDong> {
    // Nhớ tổng trước khi cập nhật, để ghi tổng đúng cho từng lần qua vạch.
    let (mut vao, mut ra) = (bo_dem.in_count, bo_dem.out_count);
    let vua_qua = bo_dem.update(cac_vat);

    for (_, chieu) in &vua_qua {
        let ten_chieu = match chieu {
            Direction::In => {
                vao += 1;
                "vao"
            }
            Direction::Out => {
                ra += 1;
                "ra"
            }
        };
        let bay_gio = chrono::Local::now().naive_local();
        let da_ghi = eventlog::append_crossing(&noi_luu.tep_qua_vach, bay_gio, ten_chieu, vao, ra);
        if let Err(loi) = da_ghi
            && events
                .send(Event::CrossingLogFailed(loi.to_string()))
                .is_err()
        {
            return Err(GiaoDienDong);
        }
    }
    Ok(!vua_qua.is_empty())
}

fn may_theo_doi_ai_moi() -> Tracker {
    Tracker::new(track::KHOANG_CACH_LON_NHAT_AI, track::SO_HINH_MAT_DAU)
}

/// Tạo luồng phân tích: nhận hình, phát hiện chuyển động, chụp và lưu ảnh.
pub fn spawn(
    frames: Receiver<Arc<Frame>>,
    commands: Receiver<Command>,
    events: Sender<Event>,
    noi_luu: NoiLuu,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let mut may_do = MotionDetector::new(0.02);
        let mut nghi = Cooldown::new(Duration::from_secs(5));
        let mut tu_chup = false;
        let mut gui_mat_na = false;
        let mut may_theo_doi = Tracker::new(track::KHOANG_CACH_LON_NHAT, track::SO_HINH_MAT_DAU);
        let mut bo_dem: Option<LineCounter> = None;
        let mut chup_khi_qua_vach = false;
        let mut luong_ai: Option<LuongAi> = None;
        let mut bat_ai = false;
        let mut dem_ai = DemAi::new();
        let mut chup_khi_so_doi = false;
        let mut vach_theo_ai = false;
        let mut may_theo_doi_ai = may_theo_doi_ai_moi();

        // Vòng lặp kết thúc khi luồng đọc hình dừng (đầu gửi bị hủy).
        while let Ok(hinh) = frames.recv() {
            // Nhận hết các lệnh đang chờ trước khi xử lý hình.
            let mut chup_tay = false;
            let mut so_dem_doi = false;
            while let Ok(lenh) = commands.try_recv() {
                match lenh {
                    Command::SetSensitivity(gia_tri) => may_do.set_sensitivity(gia_tri),
                    Command::SetAutoCapture(bat) => tu_chup = bat,
                    Command::SetCooldown(khoang) => nghi.set_period(khoang),
                    Command::CaptureNow => chup_tay = true,
                    Command::SetShowMask(bat) => gui_mat_na = bat,
                    Command::SetCaptureOnCross(bat) => chup_khi_qua_vach = bat,
                    Command::SetDetector(may_do_vat) => luong_ai = Some(chay_luong_ai(may_do_vat)),
                    Command::SetAiEnabled(bat) => {
                        bat_ai = bat;
                        if !bat {
                            dem_ai.quen();
                        }
                    }
                    Command::SetCountClass(loai) => {
                        dem_ai.dat_loai(loai);
                        // Vật loại mới không liên quan gì tới các vật đang theo dõi.
                        if vach_theo_ai {
                            may_theo_doi_ai = may_theo_doi_ai_moi();
                            if let Some(bo_dem) = &mut bo_dem {
                                bo_dem.forget_tracks();
                            }
                        }
                    }
                    Command::SetLineByAi(bat) => {
                        // Đổi nguồn vật: theo dõi lại từ đầu, nhưng giữ số đã đếm.
                        if bat != vach_theo_ai {
                            vach_theo_ai = bat;
                            may_theo_doi_ai = may_theo_doi_ai_moi();
                            if let Some(bo_dem) = &mut bo_dem {
                                bo_dem.forget_tracks();
                            }
                        }
                    }
                    Command::SetCaptureOnCount(bat) => chup_khi_so_doi = bat,
                    Command::SetLine(vach) => {
                        bo_dem = vach.map(|vach| LineCounter::new(vach, line::LE_MAC_DINH));
                        so_dem_doi = true;
                    }
                    Command::ResetCount => {
                        if let Some(bo_dem) = &mut bo_dem {
                            bo_dem.reset();
                        }
                        so_dem_doi = true;
                    }
                    Command::RestoreCount { vao, ra } => {
                        if let Some(bo_dem) = &mut bo_dem {
                            bo_dem.in_count = vao;
                            bo_dem.out_count = ra;
                        }
                        so_dem_doi = true;
                    }
                }
            }

            let mut so_ai_vua_doi = false;
            let mut co_vat_qua_vach = false;
            if let Some(luong_ai) = &luong_ai {
                // `try_send` không chờ: mô hình còn bận thì bỏ hình này.
                if bat_ai {
                    let _ = luong_ai.gui_hinh.try_send(hinh.clone());
                }
                // Chuyển các kết quả mô hình đã làm xong về giao diện.
                for ket_qua in luong_ai.ket_qua.try_iter() {
                    let su_kien = match ket_qua {
                        Err(loi) => Event::AiFailed(loi),
                        Ok(ket_qua) => {
                            let luc_nay = Instant::now();
                            let ai_bi_ngat = dem_ai.bi_ngat(luc_nay);
                            let buoc = dem_ai.nhan(&ket_qua.cac_vat, luc_nay);
                            so_ai_vua_doi |= buoc.vua_doi;

                            if vach_theo_ai && let Some(bo_dem) = &mut bo_dem {
                                // AI vừa chạy lại sau một quãng nghỉ: vị trí cũ đã lỗi thời.
                                if ai_bi_ngat {
                                    may_theo_doi_ai = may_theo_doi_ai_moi();
                                    bo_dem.forget_tracks();
                                }
                                let cac_tam = decode::centers(
                                    &ket_qua.cac_vat,
                                    dem_ai.loai,
                                    ket_qua.rong,
                                    ket_qua.cao,
                                );
                                let cac_vat = may_theo_doi_ai.update(&cac_tam);
                                match dem_qua_vach(bo_dem, cac_vat, &noi_luu, &events) {
                                    Ok(co_qua) => {
                                        co_vat_qua_vach |= co_qua;
                                        so_dem_doi |= co_qua;
                                    }
                                    Err(GiaoDienDong) => return,
                                }
                            }

                            if let Some(so) = buoc.can_ghi {
                                let da_ghi = eventlog::append_count(
                                    &noi_luu.tep_so_dem,
                                    chrono::Local::now().naive_local(),
                                    coco::ten(dem_ai.loai),
                                    so,
                                );
                                if let Err(loi) = da_ghi
                                    && events.send(Event::CountLogFailed(loi.to_string())).is_err()
                                {
                                    return;
                                }
                            }

                            Event::Objects {
                                cac_vat: ket_qua.cac_vat,
                                rong: ket_qua.rong,
                                cao: ket_qua.cao,
                                mat_ms: ket_qua.mat_ms,
                                loai: dem_ai.loai,
                                on_dinh: buoc.on_dinh,
                            }
                        }
                    };
                    if events.send(su_kien).is_err() {
                        return;
                    }
                }
            }

            let moving = may_do.update(&hinh);
            let ket_qua = Event::Motion {
                moving,
                ratio: may_do.ratio(),
            };
            if events.send(ket_qua).is_err() {
                return; // Giao diện đã đóng.
            }
            // `to_vec()` chép mặt nạ ra một bản riêng để gửi đi; bản gốc vẫn ở lại máy dò.
            // Theo dõi chạy ở mọi hình, kể cả khi không hiển thị, để số định danh liền mạch.
            let mat_na = may_do.mask();
            let cac_cum = blob::find_blobs(mat_na, MASK_W, MASK_H, blob::DIEN_TICH_NHO_NHAT);
            let cac_tam: Vec<(f32, f32)> = cac_cum.iter().map(|cum| (cum.cx, cum.cy)).collect();
            let cac_vat = may_theo_doi.update(&cac_tam);

            if !vach_theo_ai && let Some(bo_dem) = &mut bo_dem {
                match dem_qua_vach(bo_dem, cac_vat, &noi_luu, &events) {
                    Ok(co_qua) => {
                        co_vat_qua_vach |= co_qua;
                        so_dem_doi |= co_qua;
                    }
                    Err(GiaoDienDong) => return,
                }
            }
            if so_dem_doi {
                let (vao, ra) = bo_dem
                    .as_ref()
                    .map_or((0, 0), |bo_dem| (bo_dem.in_count, bo_dem.out_count));
                if events.send(Event::Count { vao, ra }).is_err() {
                    return;
                }
            }

            if gui_mat_na
                && (events.send(Event::Mask(mat_na.to_vec())).is_err()
                    || events.send(Event::Blobs(cac_cum)).is_err()
                    || events.send(Event::Tracks(cac_vat.to_vec())).is_err())
            {
                return;
            }

            // Chụp tay luôn được thực hiện; tự chụp phải qua khoảng nghỉ.
            let mut can_chup = Vec::new();
            if chup_tay {
                can_chup.push(CaptureKind::Manual);
            }
            // Ba kiểu tự chụp dùng chung khoảng nghỉ; qua vạch được xét trước.
            if co_vat_qua_vach && chup_khi_qua_vach && nghi.ready(Instant::now()) {
                can_chup.push(CaptureKind::Cross);
            }
            if so_ai_vua_doi && chup_khi_so_doi && nghi.ready(Instant::now()) {
                can_chup.push(CaptureKind::Count);
            }
            if moving && tu_chup && nghi.ready(Instant::now()) {
                can_chup.push(CaptureKind::Motion);
            }

            for kind in can_chup {
                let result = capture::chup(&hinh, kind, &noi_luu).map_err(|loi| loi.to_string());

                // Không lưu được, hoặc đầy mà không còn gì để xoá → dừng tự chụp.
                let phai_dung = match &result {
                    Err(_) => true,
                    Ok(da_chup) => matches!(da_chup.gioi_han, LimitOutcome::StillOver { .. }),
                };
                if phai_dung {
                    tu_chup = false;
                    chup_khi_qua_vach = false;
                    chup_khi_so_doi = false;
                }

                if events.send(Event::Captured { kind, result }).is_err() {
                    return;
                }
            }

            ctx.request_repaint();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{SyncSender, channel, sync_channel};

    /// Bộ tìm vật giả: luôn trả về một người ở cùng một chỗ, hoặc luôn báo lỗi.
    struct MayGia {
        so_lan_goi: Arc<AtomicUsize>,
        bao_loi: bool,
    }

    impl Detector for MayGia {
        fn detect(&mut self, _frame: &Frame) -> anyhow::Result<Vec<Detection>> {
            self.so_lan_goi.fetch_add(1, Ordering::SeqCst);
            if self.bao_loi {
                anyhow::bail!("mô hình giả bị hỏng");
            }
            Ok(vec![nguoi_gia()])
        }
    }

    fn nguoi_gia() -> Detection {
        Detection {
            x1: 10.0,
            y1: 20.0,
            x2: 110.0,
            y2: 220.0,
            score: 0.9,
            class_id: 0,
        }
    }

    /// Gửi hình đều đặn cho tới khi nhận được sự kiện thoả `la_cai_can_tim`.
    /// Kết quả AI tới không đồng bộ với hình, nên phải vừa gửi vừa chờ.
    fn gui_hinh_toi_khi(
        gui_hinh: &SyncSender<Arc<Frame>>,
        nhan_su_kien: &Receiver<Event>,
        la_cai_can_tim: impl Fn(&Event) -> bool,
    ) -> Event {
        for _ in 0..1000 {
            gui_hinh.send(hinh(false)).unwrap();
            if let Some(su_kien) = nhan_su_kien
                .try_iter()
                .find(|su_kien| la_cai_can_tim(su_kien))
            {
                return su_kien;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("chờ 5 giây mà không thấy sự kiện mong đợi");
    }

    #[test]
    fn ai_bao_vat_ve_giao_dien() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let may = MayGia {
            so_lan_goi: Arc::new(AtomicUsize::new(0)),
            bao_loi: false,
        };
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();
        gui_lenh.send(Command::SetAiEnabled(true)).unwrap();

        let su_kien = gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            matches!(su_kien, Event::Objects { .. })
        });
        let Event::Objects {
            cac_vat,
            rong,
            cao,
            mat_ms,
            ..
        } = su_kien
        else {
            unreachable!()
        };
        assert_eq!(cac_vat, [nguoi_gia()]);
        assert_eq!((rong, cao), (640, 360));
        assert!(mat_ms >= 0.0);
    }

    #[test]
    fn ai_tat_thi_khong_chay_mo_hinh() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let so_lan_goi = Arc::new(AtomicUsize::new(0));
        let may = MayGia {
            so_lan_goi: so_lan_goi.clone(),
            bao_loi: false,
        };
        // Có mô hình nhưng chưa ai bật.
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();

        for _ in 0..10 {
            gui_hinh.send(hinh(false)).unwrap();
        }
        drop(gui_hinh);

        // Đọc hết sự kiện = luồng phân tích đã xử lý xong cả 10 hình.
        let co_ket_qua_ai = nhan_su_kien
            .iter()
            .any(|su_kien| matches!(su_kien, Event::Objects { .. } | Event::AiFailed(_)));
        assert!(!co_ket_qua_ai);
        assert_eq!(so_lan_goi.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn ai_loi_thi_bao_mot_lan_roi_dung() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let so_lan_goi = Arc::new(AtomicUsize::new(0));
        let may = MayGia {
            so_lan_goi: so_lan_goi.clone(),
            bao_loi: true,
        };
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();
        gui_lenh.send(Command::SetAiEnabled(true)).unwrap();

        let su_kien = gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            matches!(su_kien, Event::AiFailed(_))
        });
        let Event::AiFailed(loi) = su_kien else {
            unreachable!()
        };
        assert!(loi.contains("mô hình giả bị hỏng"));

        // Các hình sau đó không làm mô hình chạy lại hay báo lỗi thêm.
        for _ in 0..10 {
            gui_hinh.send(hinh(false)).unwrap();
        }
        drop(gui_hinh);
        let so_loi_them = nhan_su_kien
            .iter()
            .filter(|su_kien| matches!(su_kien, Event::AiFailed(_) | Event::Objects { .. }))
            .count();
        assert_eq!(so_loi_them, 0);
        assert_eq!(so_lan_goi.load(Ordering::SeqCst), 1);
    }

    /// Bộ tìm vật giả trả về số người do bài kiểm thử điều khiển.
    struct MayDoiSo {
        so_nguoi: Arc<AtomicUsize>,
    }

    impl Detector for MayDoiSo {
        fn detect(&mut self, _frame: &Frame) -> anyhow::Result<Vec<Detection>> {
            Ok(vec![nguoi_gia(); self.so_nguoi.load(Ordering::SeqCst)])
        }
    }

    fn da_on_dinh_o(su_kien: &Event, so: usize) -> bool {
        matches!(su_kien, Event::Objects { on_dinh: Some(n), loai: 0, .. } if *n == so)
    }

    #[test]
    fn so_on_dinh_duoc_bao_ve_va_ghi_file() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let so_nguoi = Arc::new(AtomicUsize::new(1));
        let may = MayDoiSo {
            so_nguoi: so_nguoi.clone(),
        };
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();
        gui_lenh.send(Command::SetAiEnabled(true)).unwrap();

        // Kết quả đầu tiên chưa thể ổn định: số phải giữ nguyên 1 giây đã.
        let su_kien = gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            matches!(su_kien, Event::Objects { .. })
        });
        assert!(matches!(su_kien, Event::Objects { on_dinh: None, .. }));

        gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| da_on_dinh_o(su_kien, 1));
        so_nguoi.store(3, Ordering::SeqCst);
        gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| da_on_dinh_o(su_kien, 3));
        drop(gui_hinh);

        // Chưa bật chụp khi số đổi nên không có ảnh; file có đúng hai lần số ổn định.
        assert!(
            !nhan_su_kien
                .iter()
                .any(|su_kien| matches!(su_kien, Event::Captured { .. }))
        );
        assert!(!tam.path().join("captures").exists());
        let noi_dung = std::fs::read_to_string(tam.path().join("counts.csv")).unwrap();
        let cac_dong: Vec<&str> = noi_dung.lines().collect();
        assert_eq!(cac_dong.len(), 3, "{noi_dung}");
        assert_eq!(cac_dong[0], "\u{FEFF}thoi_gian,loai,so_luong");
        assert!(cac_dong[1].ends_with(",người,1"));
        assert!(cac_dong[2].ends_with(",người,3"));
    }

    #[test]
    fn chup_khi_so_dem_doi() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let so_nguoi = Arc::new(AtomicUsize::new(1));
        let may = MayDoiSo {
            so_nguoi: so_nguoi.clone(),
        };
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();
        gui_lenh.send(Command::SetAiEnabled(true)).unwrap();
        gui_lenh.send(Command::SetCaptureOnCount(true)).unwrap();

        // Lần đầu có số thì không chụp: đó chưa phải là "thay đổi".
        gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            assert!(!matches!(su_kien, Event::Captured { .. }));
            da_on_dinh_o(su_kien, 1)
        });

        so_nguoi.store(2, Ordering::SeqCst);
        let su_kien = gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            matches!(su_kien, Event::Captured { .. })
        });
        assert!(matches!(
            su_kien,
            Event::Captured {
                kind: CaptureKind::Count,
                result: Ok(_)
            }
        ));
        let nhat_ky = std::fs::read_to_string(tam.path().join("events.csv")).unwrap();
        assert!(nhat_ky.lines().nth(1).unwrap().contains(",count,"));
    }

    #[test]
    fn khong_ghi_duoc_so_dem_thi_bao_loi() {
        let tam = tempfile::tempdir().unwrap();
        // Đặt một thư mục trùng tên file CSV để việc ghi thất bại.
        std::fs::create_dir(tam.path().join("counts.csv")).unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let may = MayDoiSo {
            so_nguoi: Arc::new(AtomicUsize::new(1)),
        };
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();
        gui_lenh.send(Command::SetAiEnabled(true)).unwrap();

        gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            matches!(su_kien, Event::CountLogFailed(_))
        });
        // Số vẫn được báo về dù không ghi được file, và lỗi không lặp lại ở mọi hình.
        gui_hinh_toi_khi(&gui_hinh, &nhan_su_kien, |su_kien| {
            assert!(!matches!(su_kien, Event::CountLogFailed(_)));
            da_on_dinh_o(su_kien, 1)
        });
    }

    /// Bộ tìm vật giả: một người có khung 100×100, mép trái tại `x_trai` do bài kiểm thử đặt.
    struct MayDiChuyen {
        x_trai: Arc<AtomicUsize>,
    }

    impl Detector for MayDiChuyen {
        fn detect(&mut self, _frame: &Frame) -> anyhow::Result<Vec<Detection>> {
            let x = self.x_trai.load(Ordering::SeqCst) as f32;
            Ok(vec![Detection {
                x1: x,
                y1: 130.0,
                x2: x + 100.0,
                y2: 230.0,
                score: 0.9,
                class_id: 0,
            }])
        }
    }

    /// Cho "người" của AI đi từ trái sang phải qua vạch giữa hình, trên nền hình đứng yên.
    /// Trả về các số đếm được báo và nội dung file qua vạch (nếu có).
    fn nguoi_ai_di_qua_vach(lenh_them: Vec<Command>) -> (Vec<(u64, u64)>, Option<String>) {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        let x_trai = Arc::new(AtomicUsize::new(70));
        let may = MayDiChuyen {
            x_trai: x_trai.clone(),
        };
        gui_lenh
            .send(Command::SetLine(Some(vach_doc_giua_hinh())))
            .unwrap();
        gui_lenh.send(Command::SetDetector(Box::new(may))).unwrap();
        gui_lenh.send(Command::SetAiEnabled(true)).unwrap();
        for lenh in lenh_them {
            gui_lenh.send(lenh).unwrap();
        }

        // Mỗi bước 32 điểm = 5% chiều rộng; chờ AI thấy vị trí mới rồi mới đi tiếp.
        let mut da_thay = Vec::new();
        for buoc in 0..=12 {
            let x = 70 + buoc * 32;
            x_trai.store(x, Ordering::SeqCst);
            let mut ai_da_thay = false;
            for _ in 0..1000 {
                gui_hinh.send(hinh(false)).unwrap();
                for su_kien in nhan_su_kien.try_iter() {
                    if let Event::Objects { cac_vat, .. } = &su_kien {
                        ai_da_thay |= cac_vat[0].x1 == x as f32;
                    }
                    da_thay.push(su_kien);
                }
                if ai_da_thay {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(ai_da_thay, "AI không chạy tới bước {buoc}");
        }
        drop(gui_hinh);
        da_thay.extend(nhan_su_kien.iter());

        let cac_so = da_thay
            .iter()
            .filter_map(|su_kien| match su_kien {
                Event::Count { vao, ra } => Some((*vao, *ra)),
                _ => None,
            })
            .collect();
        let tep = std::fs::read_to_string(tam.path().join("crossings.csv")).ok();
        (cac_so, tep)
    }

    #[test]
    fn dem_qua_vach_theo_ai() {
        let (cac_so, tep) = nguoi_ai_di_qua_vach(vec![Command::SetLineByAi(true)]);
        assert_eq!(cac_so, [(0, 0), (1, 0)]);
        let tep = tep.unwrap();
        assert_eq!(tep.lines().count(), 2);
        assert!(tep.lines().nth(1).unwrap().ends_with(",vao,1,0"));
    }

    #[test]
    fn che_do_chuyen_dong_khong_dem_vat_cua_ai() {
        // Hình đứng yên nên không có cụm chuyển động nào; vật của AI không được tính.
        let (cac_so, tep) = nguoi_ai_di_qua_vach(vec![]);
        assert_eq!(cac_so, [(0, 0)]);
        assert_eq!(tep, None);
    }

    #[test]
    fn che_do_ai_khong_dem_cum_chuyen_dong() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        gui_lenh
            .send(Command::SetLine(Some(vach_doc_giua_hinh())))
            .unwrap();
        gui_lenh.send(Command::SetLineByAi(true)).unwrap();

        gui_hinh.send(hinh(false)).unwrap();
        for buoc in 0..=16 {
            gui_hinh.send(hinh_co_khoi_tai(24 + buoc * 32)).unwrap();
        }
        drop(gui_hinh);

        assert_eq!(cac_so_dem(&nhan_su_kien), [(0, 0)]);
        assert!(!tam.path().join("crossings.csv").exists());
    }

    fn giay(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn dem_ai_ghi_khi_doi_va_moi_60_giay() {
        let t = Instant::now();
        let mut dem = DemAi::new();
        let mot = [nguoi_gia()];
        let hai = [nguoi_gia(), nguoi_gia()];

        let chua = BuocDem {
            on_dinh: None,
            vua_doi: false,
            can_ghi: None,
        };
        assert_eq!(dem.nhan(&mot, t), chua);
        // Có số lần đầu: ghi file nhưng không tính là "vừa đổi".
        assert_eq!(
            dem.nhan(&mot, t + giay(1)),
            BuocDem {
                on_dinh: Some(1),
                vua_doi: false,
                can_ghi: Some(1)
            }
        );
        // Số giữ nguyên: không ghi cho tới khi đủ 60 giây kể từ lần ghi trước.
        let yen = BuocDem {
            on_dinh: Some(1),
            vua_doi: false,
            can_ghi: None,
        };
        for s in 2..=60 {
            assert_eq!(dem.nhan(&mot, t + giay(s)), yen, "giây {s}");
        }
        assert_eq!(dem.nhan(&mot, t + giay(61)).can_ghi, Some(1));
        assert_eq!(dem.nhan(&mot, t + giay(62)), yen);

        // Số đổi và giữ 1 giây: ghi ngay, và báo là vừa đổi.
        assert_eq!(dem.nhan(&hai, t + giay(63)), yen);
        assert_eq!(
            dem.nhan(&hai, t + giay(64)),
            BuocDem {
                on_dinh: Some(2),
                vua_doi: true,
                can_ghi: Some(2)
            }
        );
    }

    #[test]
    fn dem_ai_tinh_lai_sau_khi_bi_ngat_hoac_doi_loai() {
        let t = Instant::now();
        let mut dem = DemAi::new();
        let mot = [nguoi_gia()];
        dem.nhan(&mot, t);
        assert_eq!(dem.nhan(&mot, t + giay(1)).on_dinh, Some(1));

        // AI im 10 giây rồi chạy lại: số cũ bị bỏ, và lần có số lại không tính là "vừa đổi".
        assert_eq!(dem.nhan(&[], t + giay(11)).on_dinh, None);
        let buoc = dem.nhan(&[], t + giay(12));
        assert_eq!(
            (buoc.on_dinh, buoc.vua_doi, buoc.can_ghi),
            (Some(0), false, Some(0))
        );

        // Đổi sang loại 39 (không có vật nào loại đó): cũng tính lại từ đầu.
        dem.dat_loai(39);
        assert_eq!(dem.nhan(&mot, t + giay(13)).on_dinh, None);
        let buoc = dem.nhan(&mot, t + giay(14));
        assert_eq!(
            (buoc.on_dinh, buoc.vua_doi, buoc.can_ghi),
            (Some(0), false, Some(0))
        );
    }

    fn hinh(co_khoi_trang: bool) -> Arc<Frame> {
        let (rong, cao) = (640u32, 360u32);
        let mut rgb = vec![128u8; (rong * cao * 3) as usize];
        if co_khoi_trang {
            for y in 0..180 {
                for x in 0..320 {
                    let i = ((y * rong + x) * 3) as usize;
                    rgb[i..i + 3].fill(255);
                }
            }
        }
        Arc::new(Frame::from_raw(rong, cao, rgb).unwrap())
    }

    /// Khởi động luồng phân tích ghi vào thư mục tạm `tam`.
    fn khoi_dong(
        tam: &Path,
        gioi_han_byte: u64,
    ) -> (SyncSender<Arc<Frame>>, Sender<Command>, Receiver<Event>) {
        let (gui_hinh, nhan_hinh) = sync_channel(32);
        let (gui_lenh, nhan_lenh) = channel();
        let (gui_su_kien, nhan_su_kien) = channel();
        let noi_luu = NoiLuu {
            thu_muc_anh: tam.join("captures"),
            tep_su_kien: tam.join("events.csv"),
            tep_qua_vach: tam.join("crossings.csv"),
            tep_so_dem: tam.join("counts.csv"),
            gioi_han_byte,
        };
        spawn(
            nhan_hinh,
            nhan_lenh,
            gui_su_kien,
            noi_luu,
            egui::Context::default(),
        );
        (gui_hinh, gui_lenh, nhan_su_kien)
    }

    #[test]
    fn luong_phan_tich_bao_chuyen_dong() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, _gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);

        // 5 hình yên rồi 3 hình có khối trắng; tự chụp đang tắt nên không ghi gì ra đĩa.
        for _ in 0..5 {
            gui_hinh.send(hinh(false)).unwrap();
        }
        for _ in 0..3 {
            gui_hinh.send(hinh(true)).unwrap();
        }
        drop(gui_hinh); // Hết hình → luồng phân tích tự dừng.

        let ket_qua: Vec<bool> = nhan_su_kien
            .iter()
            .map(|su_kien| match su_kien {
                Event::Motion { moving, .. } => moving,
                Event::Captured { .. } => panic!("không được chụp khi tự chụp đang tắt"),
                Event::Mask(_) | Event::Blobs(_) | Event::Tracks(_) => {
                    panic!("không được gửi mặt nạ hay cụm khi chưa bật")
                }
                Event::Count { .. } | Event::CrossingLogFailed(_) => {
                    panic!("không được báo số đếm khi chưa ai đặt vạch")
                }
                Event::Objects { .. } | Event::AiFailed(_) | Event::CountLogFailed(_) => {
                    panic!("không được chạy AI khi chưa ai giao mô hình")
                }
            })
            .collect();

        assert_eq!(
            ket_qua,
            [false, false, false, false, false, false, false, true]
        );
        assert!(!tam.path().join("captures").exists());
    }

    #[test]
    fn gui_mat_na_khi_duoc_bat() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        gui_lenh.send(Command::SetShowMask(true)).unwrap();

        for _ in 0..3 {
            gui_hinh.send(hinh(false)).unwrap();
        }
        gui_hinh.send(hinh(true)).unwrap();
        drop(gui_hinh);

        let mut cac_mat_na = Vec::new();
        let mut cac_lan_tim_cum = Vec::new();
        let mut cac_lan_theo_doi = Vec::new();
        for su_kien in nhan_su_kien.iter() {
            match su_kien {
                Event::Mask(mat_na) => cac_mat_na.push(mat_na),
                Event::Blobs(cac_cum) => cac_lan_tim_cum.push(cac_cum),
                Event::Tracks(cac_vat) => cac_lan_theo_doi.push(cac_vat),
                _ => {}
            }
        }

        // Mỗi hình một mặt nạ; chỉ hình cuối (có khối trắng 25%) mới có ô bật.
        assert_eq!(cac_mat_na.len(), 4);
        let so_o = crate::motion::MASK_W * crate::motion::MASK_H;
        for mat_na in &cac_mat_na[..3] {
            assert_eq!(mat_na.len(), so_o);
            assert!(mat_na.iter().all(|o| !o));
        }
        let so_o_bat = cac_mat_na[3].iter().filter(|o| **o).count();
        assert_eq!(so_o_bat, so_o / 4);

        // Cụm cũng vậy: ba hình đầu không có, hình cuối có đúng một cụm ở góc trên trái.
        assert_eq!(cac_lan_tim_cum.len(), 4);
        assert!(
            cac_lan_tim_cum[..3]
                .iter()
                .all(|cac_cum| cac_cum.is_empty())
        );
        assert_eq!(cac_lan_tim_cum[3].len(), 1);
        let cum = &cac_lan_tim_cum[3][0];
        assert_eq!(cum.area as usize, so_o / 4);
        assert_eq!((cum.x1, cum.y1, cum.x2, cum.y2), (0.0, 0.0, 0.5, 0.5));

        // Cụm đó thành vật số 1, nằm ở tâm của cụm.
        assert_eq!(cac_lan_theo_doi.len(), 4);
        assert!(
            cac_lan_theo_doi[..3]
                .iter()
                .all(|cac_vat| cac_vat.is_empty())
        );
        assert_eq!(cac_lan_theo_doi[3].len(), 1);
        let vat = &cac_lan_theo_doi[3][0];
        assert_eq!((vat.id, vat.missed), (1, 0));
        assert_eq!((vat.cx, vat.cy), (cum.cx, cum.cy));
    }

    /// Hình xám có một khối trắng 80×80 nằm giữa chiều cao, mép trái tại `x_trai`.
    fn hinh_co_khoi_tai(x_trai: u32) -> Arc<Frame> {
        let (rong, cao) = (640u32, 360u32);
        let mut rgb = vec![128u8; (rong * cao * 3) as usize];
        for y in 140..220 {
            for x in x_trai..x_trai + 80 {
                let i = ((y * rong + x) * 3) as usize;
                rgb[i..i + 3].fill(255);
            }
        }
        Arc::new(Frame::from_raw(rong, cao, rgb).unwrap())
    }

    /// Các số đếm được báo về, theo thứ tự.
    fn cac_so_dem(nhan_su_kien: &Receiver<Event>) -> Vec<(u64, u64)> {
        nhan_su_kien
            .iter()
            .filter_map(|su_kien| match su_kien {
                Event::Count { vao, ra } => Some((vao, ra)),
                _ => None,
            })
            .collect()
    }

    fn vach_doc_giua_hinh() -> Line {
        Line {
            a: (0.5, 0.1),
            b: (0.5, 0.9),
        }
    }

    #[test]
    fn dem_khoi_di_qua_vach() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        gui_lenh
            .send(Command::SetLine(Some(vach_doc_giua_hinh())))
            .unwrap();

        // Hình nền, rồi khối trượt từ trái sang phải (mỗi hình 32 điểm = 5% chiều rộng),
        // rồi trượt ngược về.
        gui_hinh.send(hinh(false)).unwrap();
        let sang_phai: Vec<u32> = (0..=16).map(|buoc| 24 + buoc * 32).collect();
        for &x in sang_phai.iter().chain(sang_phai.iter().rev()) {
            gui_hinh.send(hinh_co_khoi_tai(x)).unwrap();
        }
        drop(gui_hinh);

        // Báo 0–0 khi nhận vạch, 1–0 khi khối qua vạch, 1–1 khi nó quay về.
        assert_eq!(cac_so_dem(&nhan_su_kien), [(0, 0), (1, 0), (1, 1)]);

        // File CSV có đúng hai lần qua vạch đó, kèm tổng tại từng thời điểm.
        let noi_dung = std::fs::read_to_string(tam.path().join("crossings.csv")).unwrap();
        let cac_dong: Vec<&str> = noi_dung.lines().collect();
        assert_eq!(cac_dong.len(), 3);
        assert_eq!(cac_dong[0], "thoi_gian,chieu,tong_vao,tong_ra");
        assert!(cac_dong[1].ends_with(",vao,1,0"));
        assert!(cac_dong[2].ends_with(",ra,1,1"));
        // Chưa bật chụp khi qua vạch nên không có ảnh nào.
        assert!(!tam.path().join("captures").exists());
    }

    /// Cho khối trượt qua vạch rồi trượt về; trả về loại của các lần chụp thành công.
    fn chup_khi_khoi_qua_lai(lenh_them: Vec<Command>) -> Vec<CaptureKind> {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        gui_lenh
            .send(Command::SetLine(Some(vach_doc_giua_hinh())))
            .unwrap();
        for lenh in lenh_them {
            gui_lenh.send(lenh).unwrap();
        }

        gui_hinh.send(hinh(false)).unwrap();
        let sang_phai: Vec<u32> = (0..=16).map(|buoc| 24 + buoc * 32).collect();
        for &x in sang_phai.iter().chain(sang_phai.iter().rev()) {
            gui_hinh.send(hinh_co_khoi_tai(x)).unwrap();
        }
        drop(gui_hinh);

        nhan_su_kien
            .iter()
            .filter_map(|su_kien| match su_kien {
                Event::Captured {
                    kind,
                    result: Ok(_),
                } => Some(kind),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn chup_moi_lan_qua_vach() {
        let da_chup = chup_khi_khoi_qua_lai(vec![
            Command::SetCaptureOnCross(true),
            Command::SetCooldown(Duration::ZERO),
        ]);
        assert_eq!(da_chup, [CaptureKind::Cross, CaptureKind::Cross]);
    }

    #[test]
    fn chup_qua_vach_cung_phai_nghi() {
        // Khoảng nghỉ mặc định 5 giây: hai lần qua vạch sát nhau chỉ chụp lần đầu.
        let da_chup = chup_khi_khoi_qua_lai(vec![Command::SetCaptureOnCross(true)]);
        assert_eq!(da_chup, [CaptureKind::Cross]);
    }

    #[test]
    fn qua_vach_va_chuyen_dong_chung_khoang_nghi() {
        // Bật cả hai kiểu tự chụp: trong một khoảng nghỉ vẫn chỉ có một ảnh.
        let da_chup = chup_khi_khoi_qua_lai(vec![
            Command::SetCaptureOnCross(true),
            Command::SetAutoCapture(true),
            Command::SetSensitivity(0.01),
        ]);
        assert_eq!(da_chup.len(), 1);
    }

    #[test]
    fn khong_ghi_duoc_csv_thi_bao_loi_ma_van_dem() {
        let tam = tempfile::tempdir().unwrap();
        // Đặt một thư mục trùng tên file CSV để việc ghi thất bại.
        std::fs::create_dir(tam.path().join("crossings.csv")).unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        gui_lenh
            .send(Command::SetLine(Some(vach_doc_giua_hinh())))
            .unwrap();

        gui_hinh.send(hinh(false)).unwrap();
        for buoc in 0..=16 {
            gui_hinh.send(hinh_co_khoi_tai(24 + buoc * 32)).unwrap();
        }
        drop(gui_hinh);

        let cac_su_kien: Vec<Event> = nhan_su_kien.iter().collect();
        let so_loi = cac_su_kien
            .iter()
            .filter(|su_kien| matches!(su_kien, Event::CrossingLogFailed(_)))
            .count();
        assert_eq!(so_loi, 1);
        assert!(
            cac_su_kien
                .iter()
                .any(|su_kien| matches!(su_kien, Event::Count { vao: 1, ra: 0 }))
        );
    }

    #[test]
    fn khong_co_vach_thi_khong_dem() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, _gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);

        gui_hinh.send(hinh(false)).unwrap();
        for buoc in 0..=16 {
            gui_hinh.send(hinh_co_khoi_tai(24 + buoc * 32)).unwrap();
        }
        drop(gui_hinh);

        assert!(cac_so_dem(&nhan_su_kien).is_empty());
    }

    #[test]
    fn dat_lai_va_dem_tiep_tu_so_cu() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);

        // Kết nối lại: đặt vạch rồi nạp số cũ, chỉ báo về một lần với số đã nạp.
        gui_lenh
            .send(Command::SetLine(Some(vach_doc_giua_hinh())))
            .unwrap();
        gui_lenh
            .send(Command::RestoreCount { vao: 7, ra: 3 })
            .unwrap();
        gui_hinh.send(hinh(false)).unwrap();
        for buoc in 0..=16 {
            gui_hinh.send(hinh_co_khoi_tai(24 + buoc * 32)).unwrap();
        }
        // Chờ luồng phân tích xử lý xong các hình trên rồi mới gửi lệnh đặt lại.
        let mut da_thay = Vec::new();
        while da_thay.last() != Some(&(8, 3)) {
            if let Event::Count { vao, ra } = nhan_su_kien.recv().unwrap() {
                da_thay.push((vao, ra));
            }
        }
        assert_eq!(da_thay, [(7, 3), (8, 3)]);

        // Đặt lại → báo 0–0. Phải chờ báo về rồi mới gửi lệnh kế: lệnh được nhận theo từng
        // hình, nên hai lệnh gửi sát nhau có thể rơi vào cùng một hình và chỉ báo một lần.
        gui_lenh.send(Command::ResetCount).unwrap();
        gui_hinh.send(hinh(false)).unwrap();
        let so_sau_dat_lai = nhan_su_kien.iter().find_map(|su_kien| match su_kien {
            Event::Count { vao, ra } => Some((vao, ra)),
            _ => None,
        });
        assert_eq!(so_sau_dat_lai, Some((0, 0)));

        // Bỏ vạch → cũng báo 0–0.
        gui_lenh.send(Command::SetLine(None)).unwrap();
        gui_hinh.send(hinh(false)).unwrap();
        drop(gui_hinh);
        assert_eq!(cac_so_dem(&nhan_su_kien), [(0, 0)]);
    }

    #[test]
    fn tu_chup_mot_lan_roi_nghi() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);
        gui_lenh.send(Command::SetAutoCapture(true)).unwrap();

        gui_hinh.send(hinh(false)).unwrap();
        for _ in 0..10 {
            gui_hinh.send(hinh(true)).unwrap();
        }
        drop(gui_hinh);

        // Chuyển động kéo dài nhiều hình nhưng khoảng nghỉ 5 giây chỉ cho chụp 1 lần.
        let so_lan_chup = nhan_su_kien
            .iter()
            .filter(|su_kien| matches!(su_kien, Event::Captured { result: Ok(_), .. }))
            .count();
        assert_eq!(so_lan_chup, 1);
    }

    #[test]
    fn chup_tay_theo_lenh() {
        let tam = tempfile::tempdir().unwrap();
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10_000_000);

        gui_lenh.send(Command::CaptureNow).unwrap();
        gui_hinh.send(hinh(false)).unwrap();
        drop(gui_hinh);

        let da_chup_tay = nhan_su_kien.iter().any(|su_kien| {
            matches!(
                su_kien,
                Event::Captured {
                    kind: CaptureKind::Manual,
                    result: Ok(_)
                }
            )
        });
        assert!(da_chup_tay);
    }

    #[test]
    fn day_dia_thi_dung_tu_chup() {
        let tam = tempfile::tempdir().unwrap();
        // Giới hạn 10 byte: ảnh đầu tiên đã vượt, và nó còn mới nên không xoá được.
        let (gui_hinh, gui_lenh, nhan_su_kien) = khoi_dong(tam.path(), 10);
        gui_lenh.send(Command::SetAutoCapture(true)).unwrap();
        gui_lenh.send(Command::SetCooldown(Duration::ZERO)).unwrap();

        gui_hinh.send(hinh(false)).unwrap();
        for _ in 0..10 {
            gui_hinh.send(hinh(true)).unwrap();
        }
        drop(gui_hinh);

        // Không có khoảng nghỉ, nhưng tự chụp phải tự tắt sau ảnh đầu tiên.
        let so_lan_chup = nhan_su_kien
            .iter()
            .filter(|su_kien| matches!(su_kien, Event::Captured { .. }))
            .count();
        assert_eq!(so_lan_chup, 1);
    }
}
