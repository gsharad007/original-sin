//! The photos of real people that tests look at. They are kept out of this
//! repository, in the folder `SIN_TEST_PHOTOS` names; without it a test that
//! needs one has nothing to check.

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

fn in_folder(folder: Option<OsString>, name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder?).join(name))
}

#[cfg(test)]
mod tests;
