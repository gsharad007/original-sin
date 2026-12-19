use std::path::{Path, PathBuf};
use std::sync::Arc;

const PREVIEWABLE: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"];

/// The picked file's preview.
#[derive(Clone, Debug, Default)]
pub enum Preview {
    /// No file is picked, or it cannot be previewed.
    #[default]
    Nothing,
    /// The file is being read.
    Loading(PathBuf),
    /// The file's bytes, ready to show.
    Ready(PathBuf, Arc<[u8]>),
    /// The file could not be read.
    Failed(PathBuf),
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

/// Whether the file's extension is one the preview can show.
#[must_use]
pub fn is_previewable(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| PREVIEWABLE.contains(&e.as_str()))
}
