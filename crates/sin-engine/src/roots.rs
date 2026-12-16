use std::path::{Path, PathBuf};

use sin_core::{Roots, RootsError};

#[derive(Debug, thiserror::Error)]
pub enum RootsFailure {
    #[error("cannot open {path}: {source}")]
    Unreachable { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Overlap(#[from] RootsError),
}

/// The library and the Takeout of a request, checked to be usable together.
///
/// # Errors
///
/// Fails when either folder is missing or one holds the other.
pub fn choose_roots(library: &Path, takeout: &Path) -> Result<Roots, RootsFailure> {
    let open = |path: &Path| {
        path.canonicalize()
            .map_err(|source| RootsFailure::Unreachable { path: path.to_path_buf(), source })
    };
    Ok(Roots::try_new(open(library)?, open(takeout)?)?)
}
