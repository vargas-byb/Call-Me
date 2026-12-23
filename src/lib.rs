//! Call-Me — conversas, mídias e anotações, feito em Rust com egui.

mod anim;
mod app;
mod data;
mod net;
mod platform;
mod screens;
mod theme;
mod three;

use std::path::PathBuf;

/// Inicia o aplicativo (usado pelo desktop e pelo Android).
pub fn run(options: eframe::NativeOptions, data_dir: PathBuf) -> eframe::Result {
    eframe::run_native(
        "Call-Me",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            platform::set_context(cc.egui_ctx.clone());
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::CallMeApp::new(data_dir, cc.egui_ctx.clone())))
        }),
    )
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("CallMe")
            .with_max_level(log::LevelFilter::Info),
    );
    platform::set_app(app.clone());
    let data_dir = app.internal_data_path().unwrap_or_else(|| PathBuf::from("."));
    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    if let Err(e) = run(options, data_dir) {
        log::error!("o app terminou com erro: {e}");
    }
}
