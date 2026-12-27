//! Telling whether another window of the app is still open.

use std::fs::{self, File};
use std::io;
use std::path::Path;

/// A window of the app that is open, as the others can tell.
#[derive(Debug)]
pub struct Window(File);

impl Window {
    /// Says that this window is open, in the app's own `folder`.
    ///
    /// # Errors
    ///
    /// Fails when the folder cannot be written, or a newer version is just
    /// being installed.
    pub fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let place = folder.join("open-windows");
        let file = File::options().create(true).truncate(false).write(true).open(place)?;
        file.try_lock_shared()?;
        Ok(Self(file))
    }

    /// Ends this window, and says whether it was the last one open. No other
    /// counts as opened until what this gives is dropped.
    #[must_use]
    pub fn close(self) -> Option<Closed> {
        self.0.unlock().and_then(|()| Ok(self.0.try_lock()?)).ok().map(|()| Closed { _all: self.0 })
    }
}

/// Every window of the app is closed.
#[derive(Debug)]
pub struct Closed {
    _all: File,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_window_to_close_is_the_last() {
        let folder = tempfile::tempdir().expect("temp");
        let own = folder.path().join("new");
        let [one, two] = [(); 2].map(|()| Window::open(&own).expect("open"));
        assert!(one.close().is_none(), "another is open");
        let closed = two.close().expect("the last");
        assert!(Window::open(&own).is_err(), "being installed");
        drop(closed);
        assert!(Window::open(&own).expect("again").close().is_some());
    }
}
