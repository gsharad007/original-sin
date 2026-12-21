use std::convert::Infallible;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// Marks a root as the library.
#[derive(Debug)]
pub struct Library(Infallible);
/// Marks a root as the Takeout.
#[derive(Debug)]
pub struct Takeout(Infallible);

/// A folder known to be the library or the Takeout, so one cannot be passed
/// for the other.
#[derive(Debug)]
pub struct Root<Side> {
    path: PathBuf,
    side: PhantomData<fn() -> Side>,
}

impl<Side> Root<Side> {
    fn new(path: PathBuf) -> Self {
        Self { path, side: PhantomData }
    }

    /// The folder.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl<Side> Clone for Root<Side> {
    fn clone(&self) -> Self {
        Self::new(self.path.clone())
    }
}

/// A library and a Takeout, neither inside the other.
#[derive(Clone, Debug)]
pub struct Roots {
    library: Root<Library>,
    takeout: Root<Takeout>,
}

/// Why two folders cannot be a library and a Takeout.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RootsError {
    /// One folder holds the other.
    #[error("library and Takeout folders must not contain one another")]
    Overlap,
}

impl Roots {
    /// Checks that neither folder holds the other.
    ///
    /// # Errors
    ///
    /// Fails when one folder holds the other.
    pub fn try_new(library: PathBuf, takeout: PathBuf) -> Result<Self, RootsError> {
        let overlap = library.starts_with(&takeout) || takeout.starts_with(&library);
        if overlap {
            return Err(RootsError::Overlap);
        }
        Ok(Self { library: Root::new(library), takeout: Root::new(takeout) })
    }

    /// The library.
    #[must_use]
    pub const fn library(&self) -> &Root<Library> {
        &self.library
    }

    /// The Takeout.
    #[must_use]
    pub const fn takeout(&self) -> &Root<Takeout> {
        &self.takeout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloned_root_keeps_its_path() {
        let root = Root::<Library>::new(PathBuf::from("lib"));
        assert_eq!(root.clone().path(), root.path());
    }
}
