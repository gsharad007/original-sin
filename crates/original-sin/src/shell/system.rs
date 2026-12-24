//! The operating system's own dialogs and file opener.

use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

pub(super) fn pick_zip() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("Takeout zip", &["zip"]).pick_file()
}

/// GPS tracks and location histories, as many as the user picks.
pub(super) fn pick_tracks() -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new()
        .add_filter("GPS track or location history", &["gpx", "json"])
        .pick_files()
}

pub(super) fn pick_music() -> Option<PathBuf> {
    let kinds = ["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "wma", "aiff", "aif"];
    rfd::FileDialog::new().add_filter("Music", &kinds).pick_file()
}

/// A file made by this app: a picture, pages or a video.
pub(super) fn pick_made() -> Option<PathBuf> {
    let kinds = [
        "jpg", "jpeg", "png", "webp", "avif", "tif", "tiff", "pdf", "mp4", "mov", "m4v", "mkv",
        "avi", "webm",
    ];
    rfd::FileDialog::new().add_filter("Pictures, PDFs and videos", &kinds).pick_file()
}

pub(super) fn pick_profile() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("Colour profile", &["icc", "icm"]).pick_file()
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
#[expect(
    clippy::print_stderr,
    reason = "the opener runs outside the app, which has no screen to report it on"
)]
pub(super) fn open_path(path: &Path) {
    if let Err(error) = try_open(path) {
        eprintln!("could not open {}: {error}", path.display());
    }
}

/// Hands `path` to the system's opener, which shows it in its usual app.
pub(super) fn try_open(path: &Path) -> std::io::Result<()> {
    Command::new(opener()).arg(path).spawn().map(drop)
}

/// The day it is.
pub(super) fn today() -> time::Date {
    time::OffsetDateTime::now_utc().date()
}

/// The user's own pictures folder, if there is one and it is not empty.
pub(super) fn pictures() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let named = std::env::var_os("XDG_PICTURES_DIR").map(PathBuf::from);
    let usual = Path::new(&home).join("Pictures");
    let holds_some =
        |folder: &PathBuf| std::fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some());
    named.into_iter().chain([usual]).find(holds_some)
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
        assert!((2025..3000).contains(&today().year()));
    }
}
