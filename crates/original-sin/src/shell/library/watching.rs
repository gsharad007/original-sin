//! Adding folders to the library and taking them out, and watching every
//! folder of the open library for photos coming and going.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use sin_library::watch::{News, Watch};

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
/// says when photos came, went or changed, or sidecars did. Sending through
/// what it gives back has it look at every file at once, and dropping that
/// stops it.
pub(crate) fn watch(folders: Vec<PathBuf>, every: Duration, post: Post) -> Sender<()> {
    let (keep, kept) = channel::<()>();
    detach(move || {
        let mut watch = Watch::new(&folders);
        loop {
            let news = match kept.recv_timeout(every) {
                Err(RecvTimeoutError::Timeout) => watch.look(),
                Ok(()) => watch.look_everywhere(),
                Err(RecvTimeoutError::Disconnected) => return,
            };
            tell(news, &post);
        }
    });
    keep
}

fn tell(news: News, post: &Post) {
    if news.photos {
        post.send(Msg::Noticed);
    }
    if !news.sidecars.is_empty() {
        post.send(Msg::Written(news.sidecars));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tests::{Inbox, Library, hear, post};

    fn heard(inbox: &Inbox) -> Msg {
        hear(inbox, |msg| match msg {
            Library::Folders(msg) => Some(msg),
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
        // WHY: the watch takes stock on its own thread, so photos are sent until one is seen
        let noticed = (0..100).find_map(|at| {
            std::fs::write(root.path().join(format!("{at}.jpg")), b"new").expect("photo");
            inbox.recv_timeout(Duration::from_millis(100)).ok()
        });
        let heard = noticed
            .map(|msg| matches!(msg, crate::app::Msg::Library(Library::Folders(Msg::Noticed))));
        assert_eq!(heard, Some(true));
        drop(watching);
    }

    #[test]
    fn asked_to_the_watch_looks_at_once_and_names_the_sidecars_written() {
        let root = tempfile::tempdir().expect("root");
        std::fs::write(root.path().join("a.jpg"), b"a").expect("photo");
        let (post, inbox) = post();
        let never = Duration::from_secs(1 << 20);
        let watching = watch(vec![root.path().to_path_buf()], never, post);
        let sidecar = root.path().join("a.jpg.xmp");
        // WHY: the watch takes stock on its own thread, so one is written until it is seen
        let noticed = (0..100).find_map(|at| {
            if at % 4 == 0 {
                std::fs::write(&sidecar, vec![b' '; at]).expect("sidecar");
            }
            watching.send(()).expect("still watching");
            inbox.recv_timeout(Duration::from_millis(100)).ok()
        });
        let is_told = |msg: &crate::app::Msg| {
            matches!(msg, crate::app::Msg::Library(Library::Folders(Msg::Written(files)))
                if *files == [sidecar.clone()])
        };
        assert!(noticed.as_ref().is_some_and(is_told), "{noticed:?}");
    }
}
