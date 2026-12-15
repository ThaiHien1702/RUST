use eframe::egui;
use std::sync::mpsc::Receiver;
use std::time::Instant;
mod frame;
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
                        Some(hinh) => chup_anh(hinh),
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

            if let Some(texture) = &self.texture {
                ui.add(egui::Image::new(texture).fit_to_exact_size(ui.available_size()));
            }
        });
    }
}

const THU_MUC_ANH: &str = "captures";

fn chup_anh(hinh: &frame::Frame) -> String {
    let duong_dan = storage::capture_path(
        std::path::Path::new(THU_MUC_ANH),
        chrono::Local::now().naive_local(),
        storage::CaptureKind::Manual,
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
