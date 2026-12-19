//! Telling the user when a newer version is out.
//!
//! Once as the window opens, unless turned off, the app asks GitHub for the
//! newest release. It only tells: the download page opens when asked, and
//! nothing is downloaded or installed by itself.

use sin_cloud::releases::{Release, is_newer};

/// This version, as built.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The project on GitHub, whose releases are asked about.
pub(crate) const REPO: &str = "gsharad007/original-sin";

#[derive(Debug, PartialEq, Eq)]
pub struct Updates {
    /// Whether to ask GitHub as the window opens.
    pub check: bool,
    /// A newer version than this one, once heard of.
    pub newer: Option<Release>,
}

impl Default for Updates {
    fn default() -> Self {
        Self { check: true, newer: None }
    }
}

#[derive(Debug)]
pub enum Msg {
    /// Turn asking on or off.
    Check(bool),
    /// The newest release GitHub knows of, if it answered.
    Heard(Option<Release>),
    /// Open the newer version's download page.
    Open,
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Cmd {
    /// Ask GitHub for the newest release.
    Ask,
    /// Open this web page in the browser.
    OpenPage(String),
}

impl Updates {
    /// What to do as the window opens.
    #[must_use]
    pub fn start(&self) -> Option<Cmd> {
        self.check.then_some(Cmd::Ask)
    }

    pub fn on(&mut self, msg: Msg) -> Option<Cmd> {
        match msg {
            Msg::Check(check) => {
                self.check = check;
                self.newer = None;
                self.start()
            }
            Msg::Heard(release) => {
                let newer = release.filter(|release| is_newer(&release.version, VERSION));
                self.newer = newer.filter(|_| self.check);
                None
            }
            Msg::Open => self.newer.take().map(|release| Cmd::OpenPage(release.page)),
        }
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
