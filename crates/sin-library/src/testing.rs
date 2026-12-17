//! Photos the library's tests share.

use std::fs;
use std::path::PathBuf;

use sin_core::ContentHash;
use tempfile::TempDir;

/// The bytes of one of the test photos, or `None` when `SIN_TEST_PHOTOS` is
/// not set.
pub(crate) fn test_photo(name: &str) -> Option<Vec<u8>> {
    Some(fs::read(sin_fixtures::photo(name)?).expect("test photo"))
}

/// A library holding the photo of an astronaut, one face looking at the
/// camera, as `a.jpg`, and two photos to look at: her and one that is gone.
/// Each has its own hash, so a thumbnail cached for one cannot stand in for
/// the other. `None` without the test photos.
pub(crate) fn astronaut_and_gone() -> Option<(TempDir, Vec<(PathBuf, ContentHash)>)> {
    let astronaut = test_photo("astronaut.jpg")?;
    let root = tempfile::tempdir().expect("root");
    fs::write(root.path().join("a.jpg"), astronaut).expect("photo");
    let (content, gone) = (ContentHash::from_bytes([7; 32]), ContentHash::from_bytes([8; 32]));
    Some((root, vec![("a.jpg".into(), content), ("gone.jpg".into(), gone)]))
}

/// A shell script named `name` in `folder` that runs `body`, to stand in
/// for a program such as ffmpeg.
#[cfg(unix)]
pub(crate) fn stand_in(folder: &std::path::Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = folder.join(name);
    fs::write(&script, format!("#!/bin/sh\n{body}\n")).expect("write");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("mode");
    script
}
