//! Asking GitHub for the newest release, and installing it or opening its
//! page.

use std::path::Path;
use std::sync::Arc;

use sin_cloud::http::Transport;
use sin_update::Installed;

use super::system::open_path;
use super::{Post, detach};
use crate::app::updates::{Cmd, Msg, REPO, Way};

/// What brings newer versions to this copy of the app.
pub(super) const fn way_of(is_flatpak: bool, is_velopack: bool) -> Way {
    match (is_flatpak, is_velopack) {
        (true, _) => Way::Store,
        (false, true) => Way::InPlace,
        (false, false) => Way::Page,
    }
}

pub(super) fn run(command: Cmd, post: Post, web: Arc<dyn Transport>) {
    match command {
        Cmd::Ask => detach(move || {
            let release = sin_cloud::releases::latest(web.as_ref(), REPO).ok();
            post.send(Msg::Heard(release));
        }),
        Cmd::Fetch(release) => detach(move || {
            let app = Installed::find();
            let is_whole = app.is_some_and(|app| app.fetch(web.as_ref(), &release).is_ok());
            post.send(Msg::Fetched(is_whole));
        }),
        Cmd::OpenPage(page) => detach(move || open_path(Path::new(&page), &post)),
    }
}

#[cfg(test)]
mod tests {
    use sin_cloud::http::Failure;
    use sin_cloud::releases::Release;

    use super::super::tests::{Canned, Inbox, post, wait_for};
    use super::*;

    fn heard(inbox: &Inbox) -> Option<Release> {
        wait_for(inbox, |msg| match msg {
            crate::app::Msg::Updates(Msg::Heard(release)) => Some(release),
            _ => None,
        })
    }

    #[test]
    fn a_copy_of_the_app_is_kept_up_to_date_by_what_installed_it() {
        assert_eq!(way_of(false, false), Way::Page);
        assert_eq!(way_of(false, true), Way::InPlace);
        assert_eq!([way_of(true, false), way_of(true, true)], [Way::Store; 2]);
    }

    #[test]
    fn a_copy_that_cannot_install_a_version_says_so() {
        let (post, inbox) = post();
        let release = Release { version: "9.0.0".into(), page: String::new() };
        run(Cmd::Fetch(release), post, Canned::new(Err(Failure::Network("offline".into()))));
        let fetched = wait_for(&inbox, |msg| match msg {
            crate::app::Msg::Updates(Msg::Fetched(whole)) => Some(whole),
            _ => None,
        });
        assert!(!fetched);
    }

    #[test]
    fn the_newest_release_is_asked_for_in_the_background() {
        let (post, inbox) = post();
        let answer = br#"{"tag_name":"v9.0.0"}"#.to_vec();
        run(Cmd::Ask, post.clone(), Canned::new(Ok(answer)));
        assert_eq!(heard(&inbox).map(|release| release.version).as_deref(), Some("9.0.0"));
        run(Cmd::Ask, post, Canned::new(Err(Failure::Network("offline".into()))));
        assert_eq!(heard(&inbox), None, "no answer tells nothing");
    }
}
