use eframe::egui;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
mod cooldown;
mod frame;
mod motion;
mod source;
mod storage;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "CamCount",
        options,
        Box::new(|cc| {
            cai_phong_chu(&cc.egui_ctx);
            Ok(Box::new(CamCountApp::new()))
        }),
    )
}

struct CamCountApp {
    hinh_moi: Option<Receiver<frame::Frame>>,
    texture: Option<egui::TextureHandle>,
    hinh_cuoi: Option<frame::Frame>,
    thong_bao: String,
    may_do: motion::MotionDetector,
    nghi: cooldown::Cooldown,
    dang_chuyen_dong: bool,
    tu_chup: bool,
    nguong_phan_tram: f32,
    nghi_giay: u64,
    so_hinh: u32,
    moc: Instant,
    hinh_moi_giay: f32,
}

impl CamCountApp {
    fn new() -> CamCountApp {
        CamCountApp {
            hinh_moi: None,
            texture: None,
            hinh_cuoi: None,
            thong_bao: String::new(),
            may_do: motion::MotionDetector::new(NGUONG_MAC_DINH / 100.0),
            nghi: cooldown::Cooldown::new(Duration::from_secs(NGHI_MAC_DINH)),
            dang_chuyen_dong: false,
            tu_chup: true,
            nguong_phan_tram: NGUONG_MAC_DINH,
            nghi_giay: NGHI_MAC_DINH,
            so_hinh: 0,
            moc: Instant::now(),
            hinh_moi_giay: 0.0,
        }
    }
}

impl eframe::App for CamCountApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.hinh_moi.is_none() && ui.button("Kết nối").clicked() {
                self.hinh_moi = Some(source::spawn_reader(
                    "1080P Web Camera".to_owned(),
                    ctx.clone(),
                ));
            }

            if let Some(nhan) = &self.hinh_moi {
                if let Ok(hinh) = nhan.try_recv() {
                    let anh = egui::ColorImage::from_rgb(
                        [hinh.width as usize, hinh.height as usize],
                        &hinh.rgb,
                    );
                    match &mut self.texture {
                        Some(texture) => texture.set(anh, egui::TextureOptions::LINEAR),
                        None => {
                            self.texture =
                                Some(ctx.load_texture("camera", anh, egui::TextureOptions::LINEAR))
                        }
                    }
                    self.so_hinh += 1;

                    self.dang_chuyen_dong = self.may_do.update(&hinh);
                    if self.dang_chuyen_dong && self.tu_chup && self.nghi.ready(Instant::now()) {
                        self.thong_bao = chup_anh(&hinh, storage::CaptureKind::Motion);
                    }

                    self.hinh_cuoi = Some(hinh);
                }
            }

            let da_qua = self.moc.elapsed().as_secs_f32();
            if da_qua >= 1.0 {
                self.hinh_moi_giay = self.so_hinh as f32 / da_qua;
                self.so_hinh = 0;
                self.moc = Instant::now();
            }
            ui.label(format!("{:.0} hình/giây", self.hinh_moi_giay));

            ui.horizontal(|ui| {
                if ui.button("📷 Chụp ảnh").clicked() {
                    self.thong_bao = match &self.hinh_cuoi {
                        Some(hinh) => chup_anh(hinh, storage::CaptureKind::Manual),
                        None => "Chưa có hình để chụp".to_owned(),
                    };
                }
                if ui.button("📂 Mở thư mục ảnh").clicked() {
                    let _ = std::fs::create_dir_all(THU_MUC_ANH);
                    let _ = std::process::Command::new("explorer")
                        .arg(THU_MUC_ANH)
                        .spawn();
                }
                ui.label(&self.thong_bao);
            });

            ui.horizontal(|ui| {
                ui.checkbox(&mut self.tu_chup, "Tự chụp khi có chuyển động");

                ui.label("Ngưỡng (% hình thay đổi):");
                if ui
                    .add(egui::Slider::new(&mut self.nguong_phan_tram, 0.5..=20.0))
                    .changed()
                {
                    self.may_do.set_sensitivity(self.nguong_phan_tram / 100.0);
                }

                ui.label("Nghỉ (giây):");
                if ui
                    .add(egui::DragValue::new(&mut self.nghi_giay).range(1..=600))
                    .changed()
                {
                    self.nghi.set_period(Duration::from_secs(self.nghi_giay));
                }
            });

            ui.label(format!(
                "Đang thay đổi: {:.1}% khung hình — {}",
                self.may_do.ratio() * 100.0,
                if self.dang_chuyen_dong {
                    "CÓ CHUYỂN ĐỘNG"
                } else {
                    "yên"
                }
            ));

            if let Some(texture) = &self.texture {
                ui.add(egui::Image::new(texture).fit_to_exact_size(ui.available_size()));
            }
        });
    }
}

const THU_MUC_ANH: &str = "captures";
const NGUONG_MAC_DINH: f32 = 2.0;
const NGHI_MAC_DINH: u64 = 5;

fn chup_anh(hinh: &frame::Frame, loai: storage::CaptureKind) -> String {
    let duong_dan = storage::capture_path(
        std::path::Path::new(THU_MUC_ANH),
        chrono::Local::now().naive_local(),
        loai,
    );
    match storage::save_jpeg(hinh, &duong_dan) {
        Ok(()) => format!("Đã lưu {}", duong_dan.display()),
        Err(loi) => format!("Lỗi khi lưu ảnh: {loi}"),
    }
}

fn cai_phong_chu(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Ok(du_lieu) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
        fonts.font_data.insert(
            "segoe".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(du_lieu)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".to_owned());
    }

    ctx.set_fonts(fonts);
}
