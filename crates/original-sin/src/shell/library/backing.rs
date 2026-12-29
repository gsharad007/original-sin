//! Backing the library up as it is on disk, once all that can be is saved.

use std::path::PathBuf;
use std::sync::Arc;

use sin_backup::Summary;
use sin_cloud::http::Transport;
use sin_engine::Cancel;

use super::writer::Unsaved;
use super::{run, stamp};
use crate::app::library::{Cmd, backup, folders};
use crate::app::tasks::Kind;
use crate::shell::{Post, detach, scans};

/// Runs a command that takes the library as it is on disk, which is all but
/// what is `unsaved`.
pub(in crate::shell) fn run_once_saved(
    command: Cmd,
    unsaved: &Unsaved,
    (post, cancel, web): (Post, Cancel, Arc<dyn Transport>),
) {
    match command {
        Cmd::Backup { root, to, deep } => {
            let left = unsaved.left_in(&root);
            detach(move || backup((root, to, deep), left, (&cancel, &post)));
        }
        Cmd::Retell { root, files } => {
            let left = unsaved.left_in(&root);
            detach(move || retell((root, files), &left, &post));
        }
        other => run(other, post, cancel, web),
    }
}

/// Tells what sidecars and records say now, but for what is still to be
/// saved, which those on disk do not have yet.
fn retell((root, files): (PathBuf, Vec<PathBuf>), left: &[(PathBuf, String)], post: &Post) {
    let mut told = sin_library::retold(&root, &files);
    told.photos.retain(|(photo, ..)| !left.iter().any(|(unsaved, _)| unsaved == photo));
    if left.iter().any(|(unsaved, _)| !root.join(unsaved).is_file()) {
        (told.albums, told.shares) = (None, None);
    }
    post.send(folders::Msg::Retold(root, files, Box::new(told)));
}

fn lacking(summary: Summary, left: Vec<(PathBuf, String)>) -> Summary {
    Summary { failed: summary.failed.into_iter().chain(left).collect(), ..summary }
}

/// Backs the library up, stamped with the time it started. What could not
/// be saved in it is `left` out, and told of.
fn backup(
    (library, folder, deep): (PathBuf, PathBuf, bool),
    left: Vec<(PathBuf, String)>,
    (cancel, post): (&Cancel, &Post),
) {
    let when = stamp();
    let report = post.progress(Kind::Backup);
    let scans = scans();
    let (from, scans) = (library.as_path(), scans.as_deref());
    let plan = sin_backup::Plan { library: from, backup: &folder, stamp: &when, deep, scans };
    let others = sin_library::folders::load(&library);
    let result = sin_backup::back_up(plan, &others, cancel, &report);
    let result = result.map(|summary| lacking(summary, left));
    let ended = backup::Report { library, folder, when, deep, result };
    post.send(backup::Msg::Done(Box::new(ended)));
}
