//! The operating system's own dialogs, which only a person can answer.

use std::path::PathBuf;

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
