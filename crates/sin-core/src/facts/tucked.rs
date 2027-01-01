//! Files a library holds without showing them.

use std::ffi::OsStr;
use std::path::Path;

/// Whether the file is within a zip, a hidden folder such as
/// `.picasaoriginals` or `.thumbnails`, or one of a network disk's own: such
/// hold copies kept for some purpose, not photos to browse.
#[must_use]
pub fn is_tucked_away(file: &Path) -> bool {
    file.parent().into_iter().flatten().any(is_own)
}

fn is_own(folder: &OsStr) -> bool {
    let is_called = |name: &str| folder.eq_ignore_ascii_case(name);
    let is_zip = Path::new(folder).extension().is_some_and(|end| end.eq_ignore_ascii_case("zip"));
    let is_hidden = folder.as_encoded_bytes().starts_with(b".");
    is_hidden || is_zip || is_called("@eadir") || is_called("$recycle.bin")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_kept_for_some_purpose_are_tucked_away() {
        let own = ["old.ZIP/a.jpg", ".picasaoriginals/a.jpg", "x/@eaDir/a.jpg", "$RECYCLE.BIN/a"];
        assert!(own.iter().all(|file| is_tucked_away(Path::new(file))));
        let shown = ["a.jpg", "2024/a.jpg", "x/.trashed-1-a.jpg", "a zip/b.zip"];
        assert!(!shown.iter().any(|file| is_tucked_away(Path::new(file))));
    }
}
