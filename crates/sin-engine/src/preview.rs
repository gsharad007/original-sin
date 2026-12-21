use std::io;
use std::path::Path;

use sin_core::Roots;

use crate::source::Opener;

/// The bytes of a file in the Takeout, read out of its zip when it is in one.
///
/// # Errors
///
/// Fails when the file or its zip cannot be read.
pub fn read_takeout_file(roots: &Roots, relative: &Path) -> io::Result<Vec<u8>> {
    Opener::default().read_all(roots.takeout().path(), relative)
}
