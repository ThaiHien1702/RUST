use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "CamCount",
        options,
        Box::new(|_cc| Ok(Box::new(CamCountApp::default()))),
    )
}

#[derive(Default)]
struct CamCountApp {}

impl eframe::App for CamCountApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("CamCount");
            ui.label("Xin chào từ Rust!");
            if ui.button("Bấm thử").clicked() {
            println!("Đã bấm!");
}
        });
    }
}