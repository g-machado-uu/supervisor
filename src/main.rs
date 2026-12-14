// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[cfg(test)]
mod demo;
mod ics;
mod ics_import;
mod model;
mod pdf;
#[cfg(test)]
mod perf_tests;
mod sheet_import;
mod storage;
mod teaching;
mod ui;

fn main() -> eframe::Result {
    // Optional: path to a data file to open instead of the last-used one.
    let data_file = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    // As the window was left on this computer. The first time it fills the
    // screen, whatever its size and scaling; 1360 × 860 is then the size it
    // returns to when no longer maximised.
    let window = storage::window_size();
    let size = window.map_or([1360.0, 860.0], |w| [w.width, w.height]);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Supervisor")
            .with_app_id("supervisor")
            .with_inner_size(size)
            .with_maximized(window.is_none_or(|w| w.maximized))
            .with_min_inner_size([storage::MIN_WINDOW.0, storage::MIN_WINDOW.1])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../packaging/supervisor.png"))
                    .expect("bundled icon is a valid PNG"),
            ),
        ..Default::default()
    };
    // On Wayland, eframe only draws when the compositor asks for a frame, so
    // also waiting for vsync when presenting adds nothing. That wait is a
    // known way for an app to hang with some drivers (NVIDIA): the window
    // stops responding until force-quit.
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native(
        "Supervisor",
        options,
        Box::new(|cc| Ok(Box::new(app::SupervisorApp::new(cc, data_file)))),
    )
}
