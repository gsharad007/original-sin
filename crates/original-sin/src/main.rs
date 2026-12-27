//! Starts the app, opening the photo or folder named on the command line, if
//! any.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use std::path::PathBuf;

use eframe::NativeOptions;
use eframe::egui::ViewportBuilder;
use original_sin::shell::Shell;
use sin_update::{Installed, Window};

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

/// The window as it first opens.
fn viewport() -> ViewportBuilder {
    // WHY: a desktop matches a window to the app's own entry, which Flatpak names after its id
    let id = std::env::var("FLATPAK_ID").unwrap_or_else(|_| "original-sin".to_owned());
    let viewport = ViewportBuilder::default().with_title(NAME).with_app_id(id);
    let icon = eframe::icon_data::from_png_bytes(ICON).unwrap_or_default();
    viewport
        .with_icon(icon)
        .with_inner_size([1120.0, 760.0])
        .with_min_inner_size([860.0, 560.0])
        .with_drag_and_drop(true)
}

/// The window, and the settings' place in the app's own `folder`.
fn options(folder: Option<PathBuf>) -> NativeOptions {
    // WHY: settings stay where earlier versions kept them, under the app's name, not its id
    let persistence_path = folder.map(|folder| folder.join("app.ron"));
    NativeOptions { viewport: viewport(), persistence_path, ..NativeOptions::default() }
}

fn main() -> eframe::Result {
    if sin_update::begin(std::env::args_os().skip(1)) {
        return Ok(());
    }
    sin_update::offer_again();
    if !original_sin::cpu::guard(original_sin::cpu::check(), alert) {
        std::process::exit(1);
    }
    let folder = eframe::storage_dir(NAME);
    let window = folder.as_ref().and_then(|folder| Window::open(folder).ok());
    let given = std::env::args_os().nth(1).and_then(|path| std::path::absolute(path).ok());
    let ended = eframe::run_native(
        NAME,
        options(folder),
        Box::new(|cc| Ok(Box::new(Shell::new(cc, given)))),
    );
    let _is_installing =
        sin_update::finish(window, Installed::find().as_ref(), env!("CARGO_PKG_VERSION"));
    ended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_can_tell_the_window_and_settings_stay_in_place() {
        let options = options(Some("own".into()));
        assert_eq!(options.persistence_path, Some(PathBuf::from("own").join("app.ron")));
        let window = options.viewport;
        assert_eq!(window.title.as_deref(), Some(NAME));
        assert_eq!(window.app_id.as_deref(), Some("original-sin"));
        assert!(window.icon.is_some_and(|icon| icon.width == 256));
    }
}
