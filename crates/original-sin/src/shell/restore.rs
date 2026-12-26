//! Effects of restoring from a backup: picking the two folders, comparing
//! them, and copying back what was asked for.

use std::path::{Path, PathBuf};

use sin_backup::{Order, Summary, Way};
use sin_engine::Cancel;

use super::dialogs::pick_folder;
use super::library::{Writer, stamp};
use super::{Post, detach};
use crate::app::restore::{Cmd, End, Look, Msg, Report, Route};
use crate::app::tasks::Kind;

/// Runs one command. The library is only read, and written to, once every
/// save before it is on disk.
pub(super) fn run(command: Cmd, post: Post, (stop, writer): (&mut Cancel, &Writer)) {
    match command {
        Cmd::PickFolder(end) => detach(move || pick(end, &post)),
        Cmd::Stop => stop.request(),
        other => {
            let stop = renewed(stop);
            writer.then(move |_| detach(move || work(other, (&stop, &post))));
        }
    }
}

/// Reads or writes the library, on a thread of its own.
fn work(command: Cmd, watched: (&Cancel, &Post)) {
    match command {
        Cmd::Compare(look) => compare(look, watched),
        Cmd::BringBack { route, order } => bring_back(route, &order, watched),
        Cmd::PickFolder(_) | Cmd::Stop => {}
    }
}

fn renewed(stop: &mut Cancel) -> Cancel {
    *stop = Cancel::default();
    stop.clone()
}

fn pick(end: End, post: &Post) {
    if let Some(folder) = pick_folder() {
        post.send(Msg::Picked(end, folder));
    }
}

fn compare(look: Look, (stop, post): (&Cancel, &Post)) {
    let result = along(&look.route, |way| {
        sin_backup::compare(way, look.deep, (stop, &post.progress(Kind::Restore)))
    });
    post.send(Msg::Compared(look, result));
}

fn bring_back(route: Route, order: &Order, (stop, post): (&Cancel, &Post)) {
    let result = along(&route, |way| {
        let watched: sin_backup::Watched<'_> = (stop, &post.progress(Kind::Restore));
        let brought = sin_backup::bring_back(way, (order, &stamp()), watched);
        brought.map(|summary| housed(way, summary))
    });
    post.send(Msg::Done(Box::new(Report { route, result })));
}

/// Keeps what is said of photos that went in the library itself, as their
/// own folder is not there; says so if that fails.
fn housed(way: Way<'_>, mut summary: Summary) -> Summary {
    let brought = sin_backup::housed(way);
    if let Err(why) = sin_library::away::house(way.library, way.scans, &brought) {
        summary.failed.push((sin_library::albums_file(way.library), why.to_string()));
    }
    summary
}

/// Does it with the folders added to the library, as the backup and the
/// library each remember them.
fn along<T>(route: &Route, work: impl FnOnce(Way<'_>) -> T) -> T {
    let Route { backup, library } = route;
    let mut others = added(backup);
    others.extend(added(library).into_iter().filter(|folder| !added(backup).contains(folder)));
    let scans = super::scans();
    work(Way { backup, library, others: &others, scans: scans.as_deref() })
}

fn added(root: &Path) -> Vec<PathBuf> {
    sin_library::folders::load(root)
}

#[cfg(test)]
mod tests;
