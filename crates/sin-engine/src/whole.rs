//! Files that are there whole or not at all.

use std::fs;
use std::path::Path;

/// Writes the file under another name until it is whole.
pub(crate) fn write(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let partial = file.with_extension("partial");
    fs::write(&partial, bytes)?;
    fs::rename(partial, file)
}
