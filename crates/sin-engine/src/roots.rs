use std::path::{Path, PathBuf};

use sin_core::{Roots, RootsError};

/// Why a library and a Takeout cannot be used together.
#[derive(Debug, thiserror::Error)]
pub enum RootsFailure {
    /// A folder is missing or cannot be opened.
    #[error("cannot open {path}: {source}")]
    Unreachable {
        /// The folder.
        path: PathBuf,
        /// Why it could not be opened.
        source: std::io::Error,
    },
    /// One folder holds the other.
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
    let roots = Roots::try_new(open(library)?, open(takeout)?)?;
    Ok(roots.with_library_chosen_as(library.to_path_buf()))
}
