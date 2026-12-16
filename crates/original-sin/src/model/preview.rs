use std::path::{Path, PathBuf};
use std::sync::Arc;

const PREVIEWABLE: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"];

#[derive(Clone, Debug, Default)]
pub enum Preview {
    #[default]
    Nothing,
    Loading(PathBuf),
    Ready(PathBuf, Arc<[u8]>),
    Failed(PathBuf),
}

impl Preview {
    #[must_use]
    pub fn is_for(&self, path: &Path) -> bool {
        match self {
            Self::Nothing => false,
            Self::Loading(of) | Self::Ready(of, _) | Self::Failed(of) => of == path,
        }
    }
}

#[must_use]
pub fn is_previewable(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| PREVIEWABLE.contains(&e.as_str()))
}
