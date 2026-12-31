//! Reading the file in doubt, and the one it is compared with, to show.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_imaging::picture;

use super::roots_of;
use crate::model::{Msg, ScanRequest, is_drawn_as_it_is};
use crate::shell::Post;

/// How large a photo that has to be decoded first is shown at least.
const SIDE: u32 = 1600;
const QUALITY: u8 = 90;

pub(super) fn load(request: &ScanRequest, path: PathBuf, post: &Post) {
    let bytes = read(request, &path).and_then(|bytes| drawable(bytes, &path));
    post.send(Msg::PreviewReady(path, bytes.map(Arc::from)));
}

/// The file's bytes: of a library photo by its whole path, or else of one
/// in the Takeout.
fn read(request: &ScanRequest, path: &Path) -> Option<Vec<u8>> {
    if path.has_root() {
        return std::fs::read(path).ok();
    }
    sin_engine::read_takeout_file(&roots_of(request).ok()?, path).ok()
}

/// The bytes as they are if the window can draw them, or else a JPEG of the
/// photo.
fn drawable(bytes: Vec<u8>, path: &Path) -> Option<Vec<u8>> {
    if is_drawn_as_it_is(path) {
        return Some(bytes);
    }
    let picture = picture::decode_at(&bytes, path, SIDE)?;
    Some(picture::encode_jpeg(&picture, QUALITY)).filter(|jpeg| !jpeg.is_empty())
}
