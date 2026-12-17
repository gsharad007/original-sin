//! Photos the library's tests share.

use std::fs;
use std::path::PathBuf;

use sin_core::ContentHash;
use tempfile::TempDir;

/// A photo of an astronaut, with one face, looking at the camera.
pub(crate) const ASTRONAUT: &[u8] = include_bytes!("../../sin-faces/tests/fixtures/astronaut.jpg");

/// A library holding the astronaut as `a.jpg`, and two photos to look at:
/// her and one that is gone. Each has its own hash, so a thumbnail cached
/// for one cannot stand in for the other.
pub(crate) fn astronaut_and_gone() -> (TempDir, Vec<(PathBuf, ContentHash)>) {
    let root = tempfile::tempdir().expect("root");
    fs::write(root.path().join("a.jpg"), ASTRONAUT).expect("photo");
    let (content, gone) = (ContentHash::from_bytes([7; 32]), ContentHash::from_bytes([8; 32]));
    (root, vec![("a.jpg".into(), content), ("gone.jpg".into(), gone)])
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
