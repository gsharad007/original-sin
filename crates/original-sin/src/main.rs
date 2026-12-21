//! Starts the app, opening the photo or folder named on the command line, if
//! any.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use eframe::egui::ViewportBuilder;
use original_sin::shell::Shell;

/// The app's name, which also names the folder its settings are kept in.
const NAME: &str = "Original Sin";

/// The window's icon: an apple, the original sin.
const ICON: &[u8] = include_bytes!("../../../packaging/icon/original-sin-256.png");

#[expect(
    clippy::print_stderr,
    reason = "the reason also reaches a terminal the app was started from"
)]
fn alert(reason: &str) {
    eprintln!("{reason}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Original Sin")
        .set_description(reason)
        .show();
}

fn main() -> eframe::Result {
    if !original_sin::cpu::guard(original_sin::cpu::check(), alert) {
        std::process::exit(1);
    }
    let mut viewport = ViewportBuilder::default()
        .with_title(NAME)
        .with_app_id("original-sin")
        .with_inner_size([1120.0, 760.0])
        .with_min_inner_size([860.0, 560.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON) {
        viewport = viewport.with_icon(icon);
    }
    // WHY: settings stay where earlier versions kept them, under the app's name, not its id
    let persistence_path = eframe::storage_dir(NAME).map(|folder| folder.join("app.ron"));
    let options = eframe::NativeOptions { viewport, persistence_path, ..Default::default() };
    let given = std::env::args_os().nth(1).and_then(|path| std::path::absolute(path).ok());
    eframe::run_native(NAME, options, Box::new(|cc| Ok(Box::new(Shell::new(cc, given)))))
}
