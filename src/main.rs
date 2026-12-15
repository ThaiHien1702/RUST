use eframe::egui;
mod frame;
mod source;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "CamCount",
        options,
        Box::new(|cc| {
            cai_phong_chu(&cc.egui_ctx);
            Ok(Box::new(CamCountApp::default()))
        }),
    )
}

#[derive(Default)]
struct CamCountApp {
    stream: Option<source::FrameStream>,
    texture: Option<egui::TextureHandle>,
}

impl eframe::App for CamCountApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.stream.is_none() && ui.button("Kết nối").clicked() {
                match source::FrameStream::open("1080P Web Camera") {
                    Ok(stream) => self.stream = Some(stream),
                    Err(loi) => println!("Lỗi: {loi}"),
                }
            }

            if let Some(stream) = &mut self.stream {
                if let Some(hinh) = stream.next_frame() {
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
                }
                ctx.request_repaint();
            }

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
