#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod catalog;
mod engine;
mod model;
mod platform;
mod store;
mod tray;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let _single_instance = match platform::SingleInstance::acquire("KyotoFocusLMG.SingleInstance") {
        Some(guard) => guard,
        None => {
            platform::message_box(
                "京都专注轻机枪",
                "京都专注轻机枪已经在运行了。",
                platform::MB_OK | platform::MB_ICONINFORMATION,
            );
            return Ok(());
        }
    };
    platform::start_power_watcher();

    // Clamp the initial and minimum window sizes to the primary monitor's
    // logical work area so the window never starts taller than the usable
    // screen on high-DPI laptops.
    let (mut width, mut height) = (1180.0_f32, 760.0_f32);
    let (mut min_width, mut min_height) = (1020.0_f32, 680.0_f32);
    if let Some((left, top, right, bottom)) = platform::work_area() {
        let scale = platform::system_dpi_scale();
        let work_w = ((right - left) / scale) as f32 - 24.0;
        let work_h = ((bottom - top) / scale) as f32 - 20.0;
        width = width.min(work_w.max(640.0));
        height = height.min(work_h.max(420.0));
        min_width = min_width.min(width);
        min_height = min_height.min(height);
    }

    // Glow/OpenGL renderer: reliable on every Windows machine without extra
    // graphics backends. The desktop-tree card is an opaque floating window
    // (see `desktop_viewport` in app.rs).
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("京都专注轻机枪 · kyoto-focus-LMG")
        .with_app_id("KyotoFocusLMG")
        .with_inner_size([width, height])
        .with_min_inner_size([min_width, min_height])
        .with_decorations(false);
    if let Some((rgba, width, height)) = assets::app_icon_rgba() {
        viewport = viewport.with_icon(egui::IconData {
            rgba,
            width,
            height,
        });
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "京都专注轻机枪",
        options,
        Box::new(|cc| Ok(Box::new(app::KyotoApp::new(cc)))),
    )
}
