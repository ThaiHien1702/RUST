use crate::analysis::{self, Command, Event};
use crate::capture;
use crate::frame::Frame;
use crate::source;
use crate::storage::CaptureKind;
use eframe::egui;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const TEN_WEBCAM: &str = "1080P Web Camera";
const NGUONG_MAC_DINH: f32 = 2.0;
const NGHI_MAC_DINH: u64 = 5;
const SO_DONG_NHAT_KY: usize = 50;

/// Ba đường liên lạc với các luồng nền, có từ lúc bấm "Kết nối".
struct KetNoi {
    hinh: Receiver<Arc<Frame>>,
    su_kien: Receiver<Event>,
    lenh: Sender<Command>,
}

pub struct CamCountApp {
    ket_noi: Option<KetNoi>,
    texture: Option<egui::TextureHandle>,
    hinh_cuoi: Option<Arc<Frame>>,
    nhat_ky: VecDeque<String>,

    dang_chuyen_dong: bool,
    ti_le: f32,
    tu_chup: bool,
    nguong_phan_tram: f32,
    nghi_giay: u64,

    so_hinh: u32,
    moc: Instant,
    hinh_moi_giay: f32,
}

impl CamCountApp {
    pub fn new() -> CamCountApp {
        CamCountApp {
            ket_noi: None,
            texture: None,
            hinh_cuoi: None,
            nhat_ky: VecDeque::new(),
            dang_chuyen_dong: false,
            ti_le: 0.0,
            tu_chup: true,
            nguong_phan_tram: NGUONG_MAC_DINH,
            nghi_giay: NGHI_MAC_DINH,
            so_hinh: 0,
            moc: Instant::now(),
            hinh_moi_giay: 0.0,
        }
    }

    /// Khởi động luồng đọc hình và luồng phân tích.
    fn ket_noi(&mut self, ctx: &egui::Context) {
        let dau_ra = source::spawn_reader(TEN_WEBCAM.to_owned(), ctx.clone());
        let (gui_lenh, nhan_lenh) = channel();
        let (gui_su_kien, nhan_su_kien) = channel();
        analysis::spawn(dau_ra.analysis, nhan_lenh, gui_su_kien, ctx.clone());

        self.ket_noi = Some(KetNoi {
            hinh: dau_ra.ui,
            su_kien: nhan_su_kien,
            lenh: gui_lenh,
        });

        // Gửi các cài đặt hiện tại xuống luồng phân tích.
        self.gui_lenh(Command::SetSensitivity(self.nguong_phan_tram / 100.0));
        self.gui_lenh(Command::SetAutoCapture(self.tu_chup));
        self.gui_lenh(Command::SetCooldown(Duration::from_secs(self.nghi_giay)));
        self.ghi_nhat_ky(format!("Kết nối tới {TEN_WEBCAM}"));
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
            self.hinh_cuoi = Some(hinh);
            self.so_hinh += 1;
        }

        for su_kien in su_kien_moi {
            match su_kien {
                Event::Motion { moving, ratio } => {
                    self.dang_chuyen_dong = moving;
                    self.ti_le = ratio;
                }
                Event::Captured(Ok(duong_dan)) => {
                    self.ghi_nhat_ky(format!("Chuyển động → đã lưu {}", ten_file(&duong_dan)));
                }
                Event::Captured(Err(loi)) => {
                    self.ghi_nhat_ky(format!("Lỗi khi lưu ảnh: {loi}"));
                }
            }
        }

        let da_qua = self.moc.elapsed().as_secs_f32();
        if da_qua >= 1.0 {
            self.hinh_moi_giay = self.so_hinh as f32 / da_qua;
            self.so_hinh = 0;
            self.moc = Instant::now();
        }
    }

    fn chup_thu_cong(&mut self) {
        let thong_bao = match &self.hinh_cuoi {
            None => "Chưa có hình để chụp".to_owned(),
            Some(hinh) => match capture::chup(hinh, CaptureKind::Manual) {
                Ok(duong_dan) => format!("Chụp tay → đã lưu {}", ten_file(&duong_dan)),
                Err(loi) => format!("Lỗi khi lưu ảnh: {loi}"),
            },
        };
        self.ghi_nhat_ky(thong_bao);
    }

    fn ve_thanh_tren(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("thanh_tren").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Nguồn: {TEN_WEBCAM}"));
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

                if ui.checkbox(&mut self.tu_chup, "Tự chụp").changed() {
                    self.gui_lenh(Command::SetAutoCapture(self.tu_chup));
                }

                ui.label("Ngưỡng (% hình thay đổi)");
                if ui
                    .add(egui::Slider::new(&mut self.nguong_phan_tram, 0.5..=20.0))
                    .changed()
                {
                    self.gui_lenh(Command::SetSensitivity(self.nguong_phan_tram / 100.0));
                }

                ui.horizontal(|ui| {
                    ui.label("Nghỉ (giây)");
                    if ui
                        .add(egui::DragValue::new(&mut self.nghi_giay).range(1..=600))
                        .changed()
                    {
                        self.gui_lenh(Command::SetCooldown(Duration::from_secs(self.nghi_giay)));
                    }
                });

                ui.separator();
                ui.label(format!("Đang thay đổi: {:.1}%", self.ti_le * 100.0));
                if self.dang_chuyen_dong {
                    ui.colored_label(egui::Color32::RED, "CÓ CHUYỂN ĐỘNG");
                } else {
                    ui.label("Yên");
                }
            });
    }

    fn ve_thanh_duoi(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("thanh_duoi").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("📷 Chụp ảnh").clicked() {
                    self.chup_thu_cong();
                }
                if ui.button("📂 Mở thư mục ảnh").clicked() {
                    let _ = std::fs::create_dir_all(capture::THU_MUC_ANH);
                    let _ = std::process::Command::new("explorer")
                        .arg(capture::THU_MUC_ANH)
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
}

fn ten_file(duong_dan: &Path) -> String {
    duong_dan
        .file_name()
        .map(|ten| ten.to_string_lossy().into_owned())
        .unwrap_or_default()
}
