use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::MediaKind;

/// What the window draws from a file's own bytes; other photos are decoded
/// first.
const DRAWN: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"];

/// The preview of a file: one in the Takeout, by its path within it, or one
/// in the library, by its whole path.
#[derive(Clone, Debug, Default)]
pub enum Preview {
    /// No file is picked, or it cannot be previewed.
    #[default]
    Nothing,
    /// The file is being read.
    Loading(PathBuf),
    /// The file's bytes, or those of a JPEG made of it, ready to show.
    Ready(PathBuf, Arc<[u8]>),
    /// The file could not be read.
    Failed(PathBuf),
}

/// What is shown of the picked file.
#[derive(Clone, Debug, Default)]
pub struct Looks {
    /// Its preview.
    pub preview: Preview,
    /// The preview of what it is compared with.
    pub beside: Preview,
    /// How sharp it is and the one it is compared with, once measured.
    pub sharpness: Option<[u16; 2]>,
}

impl Preview {
    /// Whether this preview is of the file at `path`.
    #[must_use]
    pub fn is_for(&self, path: &Path) -> bool {
        match self {
            Self::Nothing => false,
            Self::Loading(of) | Self::Ready(of, _) | Self::Failed(of) => of == path,
        }
    }
}

/// Whether the file is a photo, by its extension, which can be previewed.
#[must_use]
pub fn is_previewable(path: &Path) -> bool {
    MediaKind::from_extension(&extension_of(path)) == Some(MediaKind::Photo)
}

/// Whether the window draws a photo from its own bytes, by its extension.
#[must_use]
pub fn is_drawn_as_it_is(path: &Path) -> bool {
    DRAWN.contains(&extension_of(path).as_str())
}

fn extension_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
