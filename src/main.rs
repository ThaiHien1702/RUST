use eframe::egui;

mod analysis;
mod app;
mod capture;
mod cooldown;
mod eventlog;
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
            Ok(Box::new(app::CamCountApp::new()))
        }),
    )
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
