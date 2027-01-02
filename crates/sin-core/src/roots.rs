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
    chosen: PathBuf,
    side: PhantomData<fn() -> Side>,
}

impl<Side> Root<Side> {
    fn new(path: PathBuf) -> Self {
        Self { chosen: path.clone(), path, side: PhantomData }
    }

    /// The folder.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder by the name it was chosen by, which may lead there through
    /// a link, and on Windows is not the one the system gives.
    #[must_use]
    pub fn chosen(&self) -> &Path {
        &self.chosen
    }
}

impl<Side> Clone for Root<Side> {
    fn clone(&self) -> Self {
        Self { chosen: self.chosen.clone(), ..Self::new(self.path.clone()) }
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

    /// These, the library chosen by this name.
    #[must_use]
    pub fn with_library_chosen_as(mut self, name: PathBuf) -> Self {
        self.library.chosen = name;
        self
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
    fn cloned_roots_keep_their_paths_and_the_name_the_library_was_chosen_by() {
        let roots = Roots::try_new("lib".into(), "sent".into()).expect("apart");
        assert_eq!(roots.library().chosen(), Path::new("lib"));
        let roots = roots.with_library_chosen_as("link".into());
        let library = roots.library().clone();
        assert_eq!((library.path(), library.chosen()), (Path::new("lib"), Path::new("link")));
        assert_eq!(roots.takeout().clone().chosen(), Path::new("sent"));
    }
}
