//! What all the connections share: the library, the door and the inbox.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::door::{Code, Door};
use crate::inbox::Inbox;
use crate::library::{Library, Shown};
use crate::pictures::Easel;

/// How long a page waits for the library as it is now, before it is given
/// the one there is.
const PATIENCE: Duration = Duration::from_millis(400);

/// What the app is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// A device looks through the photos, so should be shown them as they
    /// are now: [`crate::Server::show`] says so.
    Looked,
    /// A photo has arrived, to wait until it is imported.
    Arrived,
}

/// Tells the app something, from any thread.
pub type Tell = Arc<dyn Fn(Told) + Send + Sync>;

/// The library shown, and which of the wishes for a newer one were heard.
struct Showing {
    shown: Arc<Shown>,
    asked: u64,
    answered: u64,
}

impl From<Library> for Showing {
    fn from(library: Library) -> Self {
        Self { shown: Arc::new(library.into()), asked: 0, answered: 0 }
    }
}

pub(crate) struct House {
    pub(crate) door: Door,
    pub(crate) inbox: Inbox,
    pub(crate) easel: Easel,
    showing: Mutex<Showing>,
    answered: Condvar,
    tell: Tell,
}

impl House {
    pub(crate) fn new(code: Code, inbox: PathBuf, tell: Tell) -> Self {
        Self {
            door: Door::new(code),
            inbox: Inbox::new(inbox),
            easel: Easel::default(),
            showing: Mutex::new(Library::default().into()),
            answered: Condvar::new(),
            tell,
        }
    }

    /// Shows this library from now on, or goes on with the one there is.
    pub(crate) fn show(&self, library: Option<Library>) {
        let shown = library.map(|library| Arc::new(Shown::from(library)));
        let mut showing = self.showing.lock().unwrap_or_else(PoisonError::into_inner);
        showing.answered = showing.asked;
        if let Some(shown) = shown {
            showing.shown = shown;
        }
        drop(showing);
        self.answered.notify_all();
    }

    /// The library as last shown.
    pub(crate) fn shown(&self) -> Arc<Shown> {
        let showing = self.showing.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&showing.shown)
    }

    /// The library as it is now, if the app says so in time.
    pub(crate) fn now_shown(&self) -> Arc<Shown> {
        let asked = self.ask();
        let unanswered = |showing: &mut Showing| showing.answered < asked;
        let waited = self.answered.wait_timeout_while(
            self.showing.lock().unwrap_or_else(PoisonError::into_inner),
            PATIENCE,
            unanswered,
        );
        Arc::clone(&waited.unwrap_or_else(PoisonError::into_inner).0.shown)
    }

    /// Asks the app for the library as it is now.
    fn ask(&self) -> u64 {
        let mut showing = self.showing.lock().unwrap_or_else(PoisonError::into_inner);
        showing.asked += 1;
        let asked = showing.asked;
        drop(showing);
        (self.tell)(Told::Looked);
        asked
    }

    pub(crate) fn arrived(&self) {
        (self.tell)(Told::Arrived);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::tests::{code, library};

    #[test]
    fn a_page_is_given_the_library_as_the_app_answers() {
        let house: Arc<OnceLock<Arc<House>>> = Arc::default();
        let app = Arc::clone(&house);
        let tell: Tell = Arc::new(move |told| {
            assert_eq!(told, Told::Looked);
            app.get().expect("a house").show(Some(library()));
        });
        let folder = tempfile::tempdir().expect("temp");
        let made = Arc::new(House::new(code(), folder.path().into(), tell));
        assert!(house.set(Arc::clone(&made)).is_ok());
        assert_eq!(made.shown().library.catalog.len(), 0);
        assert_eq!(made.now_shown().library.catalog.len(), 2);
        assert_eq!(made.shown().library.catalog.len(), 2);
    }

    #[test]
    fn a_page_does_not_wait_long_for_an_app_that_is_busy() {
        let folder = tempfile::tempdir().expect("temp");
        let house = House::new(code(), folder.path().into(), Arc::new(|_| ()));
        house.show(Some(library()));
        assert_eq!(house.now_shown().library.catalog.len(), 2, "the one there is");
        house.show(None);
        assert_eq!(house.shown().library.catalog.len(), 2, "nothing new");
    }
}
