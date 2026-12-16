use std::convert::Infallible;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug)]
pub struct Library(Infallible);
#[derive(Debug)]
pub struct Takeout(Infallible);

#[derive(Debug)]
pub struct Root<Side> {
    path: PathBuf,
    side: PhantomData<fn() -> Side>,
}

impl<Side> Root<Side> {
    fn new(path: PathBuf) -> Self {
        Self { path, side: PhantomData }
    }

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

#[derive(Clone, Debug)]
pub struct Roots {
    library: Root<Library>,
    takeout: Root<Takeout>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RootsError {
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

    #[must_use]
    pub const fn library(&self) -> &Root<Library> {
        &self.library
    }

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
