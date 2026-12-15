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
struct CamCountApp {}

impl eframe::App for CamCountApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("CamCount");
            ui.label("Xin chào từ Rust!");
            if ui.button("Chụp thử").clicked() {
                match source::grab_one("1080P Web Camera") {
                    Ok(hinh) => {
                        let ket_qua = image::save_buffer(
                            "thu.jpg",
                            &hinh.rgb,
                            hinh.width,
                            hinh.height,
                            image::ColorType::Rgb8,
                        );
                        println!("Đã chụp {}x{}: {:?}", hinh.width, hinh.height, ket_qua);
                    }
                    Err(loi) => println!("Lỗi: {loi}"),
                }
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
