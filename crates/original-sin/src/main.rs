#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::ViewportBuilder;
use original_sin::shell::Shell;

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
    let viewport = ViewportBuilder::default()
        .with_title("Original Sin")
        .with_inner_size([1120.0, 760.0])
        .with_min_inner_size([860.0, 560.0])
        .with_drag_and_drop(true);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Original Sin", options, Box::new(|cc| Ok(Box::new(Shell::new(cc)))))
}
