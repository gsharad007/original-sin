//! Adding folders to the library and taking them out, and watching every
//! folder of the open library for photos coming and going.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use sin_library::watch::Watch;

use super::super::{Post, detach};
use crate::app::library::folders::Msg;

/// How often the folders are looked at.
pub(crate) const EVERY: Duration = Duration::from_secs(5);

pub(super) fn add(root: &Path, folder: &Path, post: &Post) {
    post.send(Msg::Changed(sin_library::folders::add(root, folder)));
}

pub(super) fn remove(root: &Path, folder: &Path, post: &Post) {
    post.send(Msg::Changed(sin_library::folders::remove(root, folder)));
}

/// Watches the folders on a thread of its own, looking every `every`, and
/// says when photos came or went. Dropping what it gives back stops it.
pub(crate) fn watch(folders: Vec<PathBuf>, every: Duration, post: Post) -> Sender<()> {
    let (keep, kept) = channel::<()>();
    detach(move || {
        let mut watch = Watch::new(&folders);
        while kept.recv_timeout(every) == Err(RecvTimeoutError::Timeout) {
            if watch.look() {
                post.send(Msg::Noticed);
            }
        }
    });
    keep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::Msg as Library;
    use crate::shell::tests::{post, wait_for};

    fn heard(inbox: &std::sync::mpsc::Receiver<crate::app::Msg>) -> Msg {
        wait_for(inbox, |msg| match msg {
            crate::app::Msg::Library(Library::Folders(msg)) => Some(msg),
            _ => None,
        })
    }

    #[test]
    fn folders_are_added_and_taken_out() {
        let (root, other) =
            (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("other"));
        let (post, inbox) = post();
        add(root.path(), other.path(), &post);
        let Msg::Changed(Ok(folders)) = heard(&inbox) else { panic!("added") };
        assert_eq!(folders, [other.path()]);
        add(root.path(), other.path(), &post);
        assert!(matches!(heard(&inbox), Msg::Changed(Err(why)) if why.contains("overlaps")));
        remove(root.path(), other.path(), &post);
        assert!(matches!(heard(&inbox), Msg::Changed(Ok(folders)) if folders.is_empty()));
    }

    #[test]
    fn a_photo_arriving_is_noticed_until_the_watch_is_dropped() {
        let root = tempfile::tempdir().expect("root");
        let (post, inbox) = post();
        let watching = watch(vec![root.path().to_path_buf()], Duration::from_millis(20), post);
        // The watch takes stock on its own thread: photos keep arriving
        // until one comes after it did.
        let noticed = (0..100).find_map(|at| {
            std::fs::write(root.path().join(format!("{at}.jpg")), b"new").expect("photo");
            inbox.recv_timeout(Duration::from_millis(100)).ok()
        });
        let heard = noticed
            .map(|msg| matches!(msg, crate::app::Msg::Library(Library::Folders(Msg::Noticed))));
        assert_eq!(heard, Some(true));
        drop(watching);
    }
}
