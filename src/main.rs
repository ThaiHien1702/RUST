// Bản phát hành (release) chạy không kèm cửa sổ dòng lệnh màu đen.
// Bản debug vẫn giữ cửa sổ đó để xem thông báo lỗi khi đang viết code.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::Path;

mod analysis;
mod app;
mod blob;
mod capture;
mod config;
mod cooldown;
mod eventlog;
mod frame;
// Bước B5 mới nối vạch đếm vào ứng dụng; tới đó thì bỏ dòng `allow` này.
#[allow(dead_code)]
mod line;
mod motion;
mod source;
mod storage;
mod track;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "CamCount",
        options,
        Box::new(|cc| {
            cai_phong_chu(&cc.egui_ctx);
            let (cau_hinh, thong_bao) = config::Config::load(Path::new(app::TEP_CAU_HINH));
            Ok(Box::new(app::CamCountApp::new(
                cau_hinh,
                thong_bao,
                &cc.egui_ctx,
            )))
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
