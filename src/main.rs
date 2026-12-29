#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bridge;
mod engine;
mod model;
mod storage;
mod ui;

use app::VelocityApp;
use std::sync::Arc;
use ui::icons::generate_app_icon_rgba;

fn main() -> eframe::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to start async runtime");
    let handle = runtime.handle().clone();

    let icon = Arc::new(generate_app_icon_rgba());
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Velocity 1.0")
        .with_inner_size([920.0, 480.0])
        .with_min_inner_size([740.0, 360.0])
        .with_icon(icon);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Velocity",
        options,
        Box::new(move |cc| Ok(Box::new(VelocityApp::new(cc, handle)))),
    )
}
