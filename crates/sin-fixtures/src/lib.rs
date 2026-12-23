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
    let script = folder.join(name);
    // WHY: a file this process has open to write is busy, and cannot run, while a program another test starts holds it
    let write = "printf '#!/bin/sh\\n%s\\n' \"$1\" > \"$0\" && chmod 755 \"$0\"";
    let mut shell = std::process::Command::new("/bin/sh");
    let written = shell.args(["-c", write]).arg(&script).arg(body).status()?;
    if written.success() { Ok(script) } else { Err(std::io::Error::other("not written")) }
}

fn in_folder(folder: Option<OsString>, name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder?).join(name))
}

#[cfg(test)]
mod tests;
