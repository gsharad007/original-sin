//! What tests share across crates: the photos of real people they look at,
//! kept out of this repository in the folder `SIN_TEST_PHOTOS` names, the
//! videos they have ffmpeg make, and scripts that stand in for programs.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The environment variable naming the folder of test photos.
pub const FOLDER: &str = "SIN_TEST_PHOTOS";

/// Where the test photo `name` is kept, or `None` when `SIN_TEST_PHOTOS` is
/// not set. A test reads the file itself and fails when it cannot.
#[must_use]
pub fn photo(name: &str) -> Option<PathBuf> {
    in_folder(std::env::var_os(FOLDER), name)
}

/// The environment variable that says that ffmpeg must be here, so that no
/// test that needs it passes without having run.
pub const REQUIRED: &str = "SIN_REQUIRE_FFMPEG";

/// Has the real ffmpeg make `file` from what these arguments say, in the
/// file's own folder. `false` when this machine has no ffmpeg.
///
/// # Errors
///
/// When ffmpeg fails, or is missing though `SIN_REQUIRE_FFMPEG` is set.
pub fn filmed(arguments: &[&str], file: &Path) -> std::io::Result<bool> {
    let is_required = std::env::var_os(REQUIRED).is_some();
    made_by(Path::new("ffmpeg"), (arguments, file), is_required)
}

fn made_by(
    program: &Path,
    (arguments, file): (&[&str], &Path),
    is_required: bool,
) -> std::io::Result<bool> {
    let mut command = Command::new(program);
    command.args(["-nostdin", "-v", "error"]).args(arguments).arg(file);
    match command.current_dir(file.parent().unwrap_or(file)).status() {
        Ok(status) if status.success() => Ok(true),
        Ok(status) => Err(std::io::Error::other(format!("ffmpeg: {status}"))),
        Err(error) if is_required || error.kind() != std::io::ErrorKind::NotFound => Err(error),
        Err(_) => Ok(false),
    }
}

/// A shell script named `name` in `folder` that runs `body`, to stand in for
/// a program such as ffmpeg.
///
/// # Errors
///
/// When the script cannot be written or made runnable.
#[cfg(unix)]
pub fn stand_in(folder: &Path, name: &str, body: &str) -> std::io::Result<PathBuf> {
    let script = folder.join(name);
    // WHY: a file this process has open to write is busy, and cannot run, while a program another test starts holds it
    let write = "printf '#!/bin/sh\\n%s\\n' \"$1\" > \"$0\" && chmod 755 \"$0\"";
    let mut shell = Command::new("/bin/sh");
    let written = shell.args(["-c", write]).arg(&script).arg(body).status()?;
    if written.success() { Ok(script) } else { Err(std::io::Error::other("not written")) }
}

fn in_folder(folder: Option<OsString>, name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder?).join(name))
}

#[cfg(test)]
mod tests;
