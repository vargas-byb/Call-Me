//! Versão desktop, só para desenvolver e testar rápido. O app de verdade é o APK.

use std::path::PathBuf;

fn main() -> eframe::Result {
    env_logger::init();
    let data_dir = std::env::var_os("CALL_ME_DATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".call-me")))
        .unwrap_or_else(|| PathBuf::from("call-me-data"));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Call-Me")
            .with_inner_size([390.0, 800.0]),
        ..Default::default()
    };
    call_me::run(options, data_dir)
}
