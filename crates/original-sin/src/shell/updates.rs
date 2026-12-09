//! Asking GitHub for the newest release, and opening its page.

use std::path::Path;
use std::sync::Arc;

use sin_cloud::http::Transport;

use super::system::open_path;
use super::{Post, detach};
use crate::app::updates::{Cmd, Msg, REPO};

pub(super) fn run(command: Cmd, post: Post, web: Arc<dyn Transport>) {
    match command {
        Cmd::Ask => detach(move || {
            let release = sin_cloud::releases::latest(web.as_ref(), REPO).ok();
            post.send(Msg::Heard(release));
        }),
        Cmd::OpenPage(page) => detach(move || open_path(Path::new(&page))),
    }
}

#[cfg(test)]
mod tests {
    use sin_cloud::http::Failure;

    use super::super::tests::{Canned, post, wait_for};
    use super::*;

    #[test]
    fn the_newest_release_is_asked_for_in_the_background() {
        let (post, inbox) = post();
        let answer = br#"{"tag_name":"v9.0.0"}"#.to_vec();
        run(Cmd::Ask, post.clone(), Canned::new(Ok(answer)));
        let heard = wait_for(&inbox, |msg| match msg {
            crate::app::Msg::Updates(Msg::Heard(release)) => Some(release),
            _ => None,
        });
        assert_eq!(heard.map(|release| release.version).as_deref(), Some("9.0.0"));
        run(Cmd::Ask, post, Canned::new(Err(Failure::Network("offline".into()))));
        let heard = wait_for(&inbox, |msg| match msg {
            crate::app::Msg::Updates(Msg::Heard(release)) => Some(release),
            _ => None,
        });
        assert_eq!(heard, None, "no answer tells nothing");
    }
}
