use crate::analysis::{self, Command, Event};
use crate::capture::{DaChup, NoiLuu};
use crate::config::Config;
use crate::frame::Frame;
use crate::source;
use crate::storage::{self, CaptureKind, LimitOutcome, Usage};
use eframe::egui;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const TEP_CAU_HINH: &str = "config.toml";
const TEP_SU_KIEN: &str = "events.csv";
const SO_DONG_NHAT_KY: usize = 50;
/// Chờ bấy lâu sau lần đổi cài đặt cuối rồi mới ghi file, để kéo thanh trượt không ghi liên tục.
const CHO_TRUOC_KHI_LUU: Duration = Duration::from_millis(500);

/// Ba đường liên lạc với các luồng nền, có từ lúc bấm "Kết nối".
struct KetNoi {
    hinh: Receiver<Arc<Frame>>,
    su_kien: Receiver<Event>,
    lenh: Sender<Command>,
}

pub struct CamCountApp {
    cau_hinh: Config,
    cau_hinh_doi_luc: Option<Instant>,

    ket_noi: Option<KetNoi>,
    texture: Option<egui::TextureHandle>,
    nhat_ky: VecDeque<String>,
    canh_bao: Option<String>,

    dang_chuyen_dong: bool,
    ti_le: f32,
    dung_luong: Usage,

    so_hinh: u32,
    moc: Instant,
    hinh_moi_giay: f32,
}

impl CamCountApp {
    pub fn new(cau_hinh: Config, thong_bao: Option<String>) -> CamCountApp {
        let hom_nay = chrono::Local::now().date_naive();
        let dung_luong =
            storage::usage(Path::new(&cau_hinh.capture_dir), hom_nay).unwrap_or_default();

        let mut app = CamCountApp {
            cau_hinh,
            cau_hinh_doi_luc: None,
            ket_noi: None,
            texture: None,
            nhat_ky: VecDeque::new(),
            canh_bao: None,
            dang_chuyen_dong: false,
            ti_le: 0.0,
            dung_luong,
            so_hinh: 0,
            moc: Instant::now(),
            hinh_moi_giay: 0.0,
        };
        if let Some(thong_bao) = thong_bao {
            app.ghi_nhat_ky(thong_bao);
        }
        app
    }

    fn noi_luu(&self) -> NoiLuu {
        NoiLuu {
            thu_muc_anh: PathBuf::from(&self.cau_hinh.capture_dir),
            tep_su_kien: PathBuf::from(TEP_SU_KIEN),
            gioi_han_byte: self.cau_hinh.max_capture_bytes,
        }
    }

    /// Khởi động luồng đọc hình và luồng phân tích.
    fn ket_noi(&mut self, ctx: &egui::Context) {
        let dau_ra = source::spawn_reader(self.cau_hinh.source.clone(), ctx.clone());
        let (gui_lenh, nhan_lenh) = channel();
        let (gui_su_kien, nhan_su_kien) = channel();
        analysis::spawn(
            dau_ra.analysis,
            nhan_lenh,
            gui_su_kien,
            self.noi_luu(),
            ctx.clone(),
        );

        self.ket_noi = Some(KetNoi {
            hinh: dau_ra.ui,
            su_kien: nhan_su_kien,
            lenh: gui_lenh,
        });

        // Gửi các cài đặt hiện tại xuống luồng phân tích.
        self.gui_lenh(Command::SetSensitivity(self.cau_hinh.sensitivity));
        self.gui_lenh(Command::SetAutoCapture(self.cau_hinh.auto_capture));
        self.gui_lenh(Command::SetCooldown(Duration::from_secs(
            self.cau_hinh.cooldown_secs,
        )));
        self.ghi_nhat_ky(format!("Kết nối tới {}", self.cau_hinh.source));
    }

    fn gui_lenh(&self, lenh: Command) {
        if let Some(ket_noi) = &self.ket_noi {
            let _ = ket_noi.lenh.send(lenh);
        }
    }

    fn ghi_nhat_ky(&mut self, noi_dung: String) {
        let gio = chrono::Local::now().format("%H:%M:%S");
        self.nhat_ky.push_back(format!("{gio} {noi_dung}"));
        if self.nhat_ky.len() > SO_DONG_NHAT_KY {
            self.nhat_ky.pop_front();
        }
    }

    /// Đánh dấu cài đặt vừa đổi; file sẽ được ghi sau một lúc.
    fn danh_dau_cau_hinh_doi(&mut self) {
        self.cau_hinh_doi_luc = Some(Instant::now());
    }

    fn luu_cau_hinh_neu_can(&mut self, ctx: &egui::Context) {
        let Some(doi_luc) = self.cau_hinh_doi_luc else {
            return;
        };
        if doi_luc.elapsed() < CHO_TRUOC_KHI_LUU {
            ctx.request_repaint_after(CHO_TRUOC_KHI_LUU);
            return;
        }
        self.cau_hinh_doi_luc = None;
        if let Err(loi) = self.cau_hinh.save(Path::new(TEP_CAU_HINH)) {
            self.ghi_nhat_ky(format!("Không lưu được cài đặt: {loi}"));
        }
    }

    /// Lấy hình mới và các sự kiện từ luồng nền. Không bao giờ chờ.
    fn nhan_du_lieu(&mut self, ctx: &egui::Context) {
        let mut hinh_moi = None;
        let mut su_kien_moi = Vec::new();
        if let Some(ket_noi) = &self.ket_noi {
            hinh_moi = ket_noi.hinh.try_recv().ok();
            su_kien_moi.extend(ket_noi.su_kien.try_iter());
        }

        if let Some(hinh) = hinh_moi {
            let anh =
                egui::ColorImage::from_rgb([hinh.width as usize, hinh.height as usize], &hinh.rgb);
            match &mut self.texture {
                Some(texture) => texture.set(anh, egui::TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture("camera", anh, egui::TextureOptions::LINEAR))
                }
            }
            self.so_hinh += 1;
        }

        for su_kien in su_kien_moi {
            match su_kien {
                Event::Motion { moving, ratio } => {
                    self.dang_chuyen_dong = moving;
                    self.ti_le = ratio;
                }
                Event::Captured { kind, result } => self.xu_ly_da_chup(kind, result),
            }
        }

        let da_qua = self.moc.elapsed().as_secs_f32();
        if da_qua >= 1.0 {
            self.hinh_moi_giay = self.so_hinh as f32 / da_qua;
            self.so_hinh = 0;
            self.moc = Instant::now();
        }
    }

    fn xu_ly_da_chup(&mut self, kind: CaptureKind, result: Result<DaChup, String>) {
        let nguon = match kind {
            CaptureKind::Motion => "Chuyển động",
            CaptureKind::Manual => "Chụp tay",
        };

        let da_chup = match result {
            Ok(da_chup) => da_chup,
            Err(loi) => {
                self.ghi_nhat_ky(format!("{nguon} → lỗi khi lưu ảnh: {loi}"));
                self.dung_tu_chup("Không lưu được ảnh. Đã tắt tự chụp.");
                return;
            }
        };

        self.dung_luong = da_chup.dung_luong;
        self.ghi_nhat_ky(format!("{nguon} → đã lưu {}", ten_file(&da_chup.duong_dan)));

        match da_chup.gioi_han {
            LimitOutcome::Ok => {}
            LimitOutcome::Deleted(so_anh) => {
                self.ghi_nhat_ky(format!(
                    "Thư mục ảnh vượt giới hạn → đã xoá {so_anh} ảnh cũ nhất"
                ));
            }
            LimitOutcome::StillOver { deleted } => {
                if deleted > 0 {
                    self.ghi_nhat_ky(format!("Đã xoá {deleted} ảnh cũ nhất"));
                }
                self.dung_tu_chup("Thư mục ảnh đã đầy và chỉ còn ảnh dưới 1 giờ. Đã tắt tự chụp.");
            }
        }
    }

    /// Tắt tự chụp và hiện cảnh báo. Luồng phân tích đã tự tắt phía nó.
    fn dung_tu_chup(&mut self, ly_do: &str) {
        self.canh_bao = Some(ly_do.to_owned());
        if self.cau_hinh.auto_capture {
            self.cau_hinh.auto_capture = false;
            self.ghi_nhat_ky(ly_do.to_owned());
        }
    }

    fn ve_thanh_tren(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("thanh_tren").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Nguồn: {}", self.cau_hinh.source));
                if self.ket_noi.is_none() && ui.button("Kết nối").clicked() {
                    self.ket_noi(ctx);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.ket_noi.is_some() {
                        ui.label(format!("● Đang chạy · {:.0} hình/giây", self.hinh_moi_giay));
                    } else {
                        ui.label("○ Chưa kết nối");
                    }
                });
            });
        });
    }

    fn ve_cai_dat(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("cai_dat")
            .resizable(false)
            .exact_width(230.0)
            .show(ctx, |ui| {
                ui.heading("Chuyển động");

                if ui
                    .checkbox(&mut self.cau_hinh.auto_capture, "Tự chụp")
                    .changed()
                {
                    self.gui_lenh(Command::SetAutoCapture(self.cau_hinh.auto_capture));
                    if self.cau_hinh.auto_capture {
                        self.canh_bao = None;
                    }
                    self.danh_dau_cau_hinh_doi();
                }

                ui.label("Ngưỡng (% hình thay đổi)");
                let mut phan_tram = self.cau_hinh.sensitivity * 100.0;
                if ui
                    .add(egui::Slider::new(&mut phan_tram, 0.5..=20.0))
                    .changed()
                {
                    self.cau_hinh.sensitivity = phan_tram / 100.0;
                    self.gui_lenh(Command::SetSensitivity(self.cau_hinh.sensitivity));
                    self.danh_dau_cau_hinh_doi();
                }

                ui.horizontal(|ui| {
                    ui.label("Nghỉ (giây)");
                    if ui
                        .add(egui::DragValue::new(&mut self.cau_hinh.cooldown_secs).range(1..=600))
                        .changed()
                    {
                        self.gui_lenh(Command::SetCooldown(Duration::from_secs(
                            self.cau_hinh.cooldown_secs,
                        )));
                        self.danh_dau_cau_hinh_doi();
                    }
                });

                ui.separator();
                ui.label(format!("Đang thay đổi: {:.1}%", self.ti_le * 100.0));
                if self.dang_chuyen_dong {
                    ui.colored_label(egui::Color32::RED, "CÓ CHUYỂN ĐỘNG");
                } else {
                    ui.label("Yên");
                }

                ui.separator();
                ui.heading("Lưu trữ");
                ui.label(format!("Ảnh hôm nay: {}", self.dung_luong.today));
                ui.label(format!(
                    "Dung lượng: {} / {}",
                    doc_dung_luong(self.dung_luong.bytes),
                    doc_dung_luong(self.cau_hinh.max_capture_bytes)
                ));

                if let Some(canh_bao) = &self.canh_bao {
                    ui.separator();
                    ui.colored_label(egui::Color32::RED, canh_bao);
                }
            });
    }

    fn ve_thanh_duoi(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("thanh_duoi").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("📷 Chụp ảnh").clicked() {
                    if self.ket_noi.is_some() {
                        self.gui_lenh(Command::CaptureNow);
                    } else {
                        self.ghi_nhat_ky("Chưa có hình để chụp".to_owned());
                    }
                }
                if ui.button("📂 Mở thư mục ảnh").clicked() {
                    let _ = std::fs::create_dir_all(&self.cau_hinh.capture_dir);
                    let _ = std::process::Command::new("explorer")
                        .arg(Path::new(&self.cau_hinh.capture_dir))
                        .spawn();
                }
            });

            egui::ScrollArea::vertical()
                .max_height(110.0)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for dong in &self.nhat_ky {
                        ui.label(dong);
                    }
                });
        });
    }
}

impl eframe::App for CamCountApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.nhan_du_lieu(ctx);
        self.luu_cau_hinh_neu_can(ctx);

        self.ve_thanh_tren(ctx);
        self.ve_cai_dat(ctx);
        self.ve_thanh_duoi(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(texture) = &self.texture {
                ui.centered_and_justified(|ui| {
                    ui.add(egui::Image::new(texture).fit_to_exact_size(ui.available_size()));
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Bấm \"Kết nối\" để xem hình từ camera");
                });
            }
        });
    }

    /// Ghi cài đặt còn dang dở khi đóng cửa sổ.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.cau_hinh_doi_luc.is_some() {
            let _ = self.cau_hinh.save(Path::new(TEP_CAU_HINH));
        }
    }
}

fn ten_file(duong_dan: &Path) -> String {
    duong_dan
        .file_name()
        .map(|ten| ten.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Đổi số byte thành chữ dễ đọc: "18.2 MB", "5.0 GB".
fn doc_dung_luong(so_byte: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    let so_byte = so_byte as f64;
    if so_byte >= GB {
        format!("{:.1} GB", so_byte / GB)
    } else {
        format!("{:.1} MB", so_byte / MB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_dung_luong_mb_va_gb() {
        assert_eq!(doc_dung_luong(0), "0.0 MB");
        assert_eq!(doc_dung_luong(18 * 1024 * 1024), "18.0 MB");
        assert_eq!(doc_dung_luong(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
