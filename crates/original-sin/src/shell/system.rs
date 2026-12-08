//! The operating system's own dialogs and file opener.

use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

pub(super) fn pick_zip() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("Takeout zip", &["zip"]).pick_file()
}

pub(super) fn pick_gpx() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("GPS track", &["gpx"]).pick_file()
}

pub(super) fn save_file(name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_file_name(name).save_file()
}

pub(super) const fn opener() -> &'static str {
    if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// Opens a folder in the file manager, or a file in its default app.
pub(super) fn open_path(path: &Path) {
    if let Err(error) = Command::new(opener()).arg(path).spawn() {
        eprintln!("could not open {}: {error}", path.display());
    }
}

/// Today's month and day, for "On this day".
pub(super) fn today() -> (u8, u8) {
    let now = time::OffsetDateTime::now_utc();
    (u8::from(now.month()), now.day())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opener_matches_the_platform_and_today_is_a_real_day() {
        let expected = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        assert_eq!(opener(), expected);
        let (month, day) = today();
        assert!((1..=12).contains(&month) && (1..=31).contains(&day));
    }
}
