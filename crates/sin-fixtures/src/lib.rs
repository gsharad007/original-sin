//! What tests share across crates: the photos of real people they look at,
//! kept out of this repository in the folder `SIN_TEST_PHOTOS` names, and
//! scripts that stand in for programs such as ffmpeg.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::PathBuf;

/// The environment variable naming the folder of test photos.
pub const FOLDER: &str = "SIN_TEST_PHOTOS";

/// Where the test photo `name` is kept, or `None` when `SIN_TEST_PHOTOS` is
/// not set. A test reads the file itself and fails when it cannot.
#[must_use]
pub fn photo(name: &str) -> Option<PathBuf> {
    in_folder(std::env::var_os(FOLDER), name)
}

/// A shell script named `name` in `folder` that runs `body`, to stand in for
/// a program such as ffmpeg.
///
/// # Errors
///
/// When the script cannot be written or made runnable.
#[cfg(unix)]
pub fn stand_in(folder: &std::path::Path, name: &str, body: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let script = folder.join(name);
    std::fs::write(&script, format!("#!/bin/sh\n{body}\n"))?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
    Ok(script)
}

fn in_folder(folder: Option<OsString>, name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder?).join(name))
}

#[cfg(test)]
mod tests;
