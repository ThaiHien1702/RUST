use eframe::egui;
use std::sync::mpsc::Receiver;
use std::time::Instant;
mod frame;
mod source;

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
    so_hinh: u32,
    moc: Instant,
    hinh_moi_giay: f32,
}

impl CamCountApp {
    fn new() -> CamCountApp {
        CamCountApp {
            hinh_moi: None,
            texture: None,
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
                }
            }

            let da_qua = self.moc.elapsed().as_secs_f32();
            if da_qua >= 1.0 {
                self.hinh_moi_giay = self.so_hinh as f32 / da_qua;
                self.so_hinh = 0;
                self.moc = Instant::now();
            }
            ui.label(format!("{:.0} hình/giây", self.hinh_moi_giay));

            if let Some(texture) = &self.texture {
                ui.add(egui::Image::new(texture).fit_to_exact_size(ui.available_size()));
            }
        });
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
