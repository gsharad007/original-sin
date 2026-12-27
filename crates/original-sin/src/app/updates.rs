//! Telling the user when a newer version is out.
//!
//! Once as the window opens, unless turned off, the app asks GitHub for the
//! newest release. It only tells: when asked, the download page opens, or a
//! copy that can install the newer version itself fetches it. Nothing is
//! downloaded or installed unasked.

use sin_cloud::releases::{Release, is_newer};

/// This version, as built.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The project on GitHub, whose releases are asked about.
pub(crate) const REPO: &str = "gsharad007/original-sin";

/// What brings a newer version to this copy of the app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Way {
    /// The user, from the download page.
    #[default]
    Page,
    /// The app itself, once asked and closed.
    InPlace,
    /// The app store it came from, so it neither asks nor tells.
    Store,
}

/// How far a newer version has got.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Told,
    Fetching,
    /// Fetched, and installed once the app is closed.
    Ready,
    /// It could not be fetched, so its page is offered.
    Failed,
}

impl Step {
    const fn after(is_whole: bool) -> Self {
        if is_whole { Self::Ready } else { Self::Failed }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Updates {
    /// Whether to ask GitHub as the window opens.
    pub check: bool,
    /// A newer version than this one, once heard of.
    pub newer: Option<Release>,
    pub way: Way,
    pub step: Step,
}

impl Default for Updates {
    fn default() -> Self {
        Self { check: true, newer: None, way: Way::default(), step: Step::default() }
    }
}

#[derive(Debug)]
pub enum Msg {
    /// Turn asking on or off.
    Check(bool),
    /// The newest release GitHub knows of, if it answered.
    Heard(Option<Release>),
    /// Fetch the newer version, or open its download page.
    Open,
    /// Whether the newer version was fetched.
    Fetched(bool),
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Cmd {
    /// Ask GitHub for the newest release.
    Ask,
    /// Fetch this release, to install once the app is closed.
    Fetch(Release),
    /// Open this web page in the browser.
    OpenPage(String),
}

impl Updates {
    /// What to do as the window opens.
    #[must_use]
    pub fn start(&self) -> Option<Cmd> {
        (self.check && self.way != Way::Store).then_some(Cmd::Ask)
    }

    pub fn on(&mut self, msg: Msg) -> Option<Cmd> {
        let is_news = |release: &Release| is_newer(&release.version, VERSION);
        match msg {
            Msg::Check(check) => return self.check(check),
            Msg::Open => return self.open(),
            Msg::Heard(release) => self.newer = release.filter(|one| self.check && is_news(one)),
            Msg::Fetched(whole) => self.step = Step::after(whole),
        }
        None
    }

    /// Turns asking on or off; what is already fetched, or being, is still
    /// told of.
    fn check(&mut self, check: bool) -> Option<Cmd> {
        self.check = check;
        if matches!(self.step, Step::Fetching | Step::Ready) {
            return None;
        }
        self.newer = None;
        self.start()
    }

    fn open(&mut self) -> Option<Cmd> {
        match (self.step, self.way) {
            (Step::Fetching | Step::Ready, _) => None,
            (Step::Told, Way::InPlace) => self.fetch(),
            (Step::Told | Step::Failed, _) => Some(Cmd::OpenPage(self.newer.take()?.page)),
        }
    }

    fn fetch(&mut self) -> Option<Cmd> {
        let release = self.newer.clone()?;
        self.step = Step::Fetching;
        Some(Cmd::Fetch(release))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release { version: version.into(), page: format!("https://github.com/a/b/v{version}") }
    }

    #[test]
    fn the_releases_asked_about_are_this_project_s() {
        assert_eq!(env!("CARGO_PKG_REPOSITORY"), format!("https://github.com/{REPO}"));
    }

    #[test]
    fn a_newer_version_is_told_and_its_page_opens() {
        let mut updates = Updates::default();
        assert_eq!(updates.start(), Some(Cmd::Ask));
        assert_eq!(updates.on(Msg::Heard(Some(release("999.0.0")))), None);
        assert_eq!(updates.newer, Some(release("999.0.0")));
        let page = "https://github.com/a/b/v999.0.0".to_owned();
        assert_eq!(updates.on(Msg::Open), Some(Cmd::OpenPage(page)));
        assert_eq!(updates.newer, None, "once opened it is not shown again");
    }

    #[test]
    fn this_version_or_older_or_no_answer_says_nothing() {
        let mut updates = Updates::default();
        for heard in [Some(release(VERSION)), Some(release("0.0.1")), None] {
            assert_eq!(updates.on(Msg::Heard(heard)), None);
            assert_eq!(updates.newer, None);
        }
        assert_eq!(updates.on(Msg::Open), None);
    }

    #[test]
    fn a_copy_that_can_installs_the_newer_version_itself_once_asked() {
        let mut updates = Updates { way: Way::InPlace, ..Updates::default() };
        assert_eq!((updates.on(Msg::Open), updates.step), (None, Step::Told), "nothing is out");
        drop(updates.on(Msg::Heard(Some(release("999.0.0")))));
        assert_eq!(
            (updates.on(Msg::Open), updates.step),
            (Some(Cmd::Fetch(release("999.0.0"))), Step::Fetching)
        );
        assert_eq!(updates.on(Msg::Open), None, "once is enough");
        assert_eq!(updates.on(Msg::Check(false)), None);
        assert_eq!(updates.newer, Some(release("999.0.0")), "still told of");
        assert_eq!((updates.on(Msg::Fetched(true)), updates.step), (None, Step::Ready));
        assert_eq!(updates.on(Msg::Open), None);
        assert_eq!((updates.on(Msg::Fetched(false)), updates.step), (None, Step::Failed));
        let page = Cmd::OpenPage("https://github.com/a/b/v999.0.0".to_owned());
        assert_eq!(updates.on(Msg::Open), Some(page), "the page is still there");
    }

    #[test]
    fn a_copy_from_an_app_store_leaves_newer_versions_to_it() {
        let updates = Updates { way: Way::Store, ..Updates::default() };
        assert_eq!(updates.start(), None);
    }

    #[test]
    fn turned_off_it_neither_asks_nor_tells() {
        let mut updates = Updates::default();
        drop(updates.on(Msg::Heard(Some(release("999.0.0")))));
        assert_eq!(updates.on(Msg::Check(false)), None);
        assert_eq!((updates.newer.clone(), updates.start()), (None, None));
        assert_eq!(updates.on(Msg::Heard(Some(release("999.0.0")))), None);
        assert_eq!(updates.newer, None, "an answer already on its way is ignored");
        assert_eq!(updates.on(Msg::Check(true)), Some(Cmd::Ask));
    }
}
