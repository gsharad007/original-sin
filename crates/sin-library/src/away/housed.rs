//! Photos of an added folder that is not there, brought back from a backup
//! into the library itself.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use sin_catalog::{Albums, Moves};

use super::notes::{self, Notes};
use super::photos;
use crate::folders;
use crate::sidecar::{load_albums, save_albums, write_meta_of};

/// Where photos were, with where in the library they are now.
type Housed<'a> = HashMap<&'a Path, &'a Path>;

/// Puts photos brought back into the library in the albums they were in at
/// their full paths, and writes what waited for them beside them.
///
/// Each photo is given by its full path and its new one. What is kept under
/// a full path stays only if the photo there is still known, as its disk
/// may be back one day.
///
/// # Errors
///
/// Fails when the albums, or what waited, cannot be written.
pub fn house(root: &Path, scans: Option<&Path>, brought: &[(PathBuf, PathBuf)]) -> io::Result<()> {
    let there = brought.iter().filter(|(_, to)| root.join(to).is_file());
    let housed: Housed<'_> = there.map(|(from, to)| (from.as_path(), to.as_path())).collect();
    if housed.is_empty() {
        return Ok(());
    }
    let known = known(root, scans);
    join_albums(root, &housed, &known).and_then(|()| write_waiting(root, &housed, &known))
}

/// The photos known in the folders added to the library.
fn known(root: &Path, scans: Option<&Path>) -> HashSet<PathBuf> {
    let read = |folder: PathBuf| {
        photos(&folder, scans).into_iter().map(move |facts| folder.join(facts.path))
    };
    folders::load(root).into_iter().flat_map(read).collect()
}

fn join_albums(root: &Path, housed: &Housed<'_>, known: &HashSet<PathBuf>) -> io::Result<()> {
    let before = load_albums(root);
    let albums = joined(before.clone(), housed, known);
    if albums == before { Ok(()) } else { save_albums(root, &albums) }
}

fn joined(mut albums: Albums, housed: &Housed<'_>, known: &HashSet<PathBuf>) -> Albums {
    let named = |from: &Path| -> Vec<String> {
        albums.albums_of(from).into_iter().map(ToOwned::to_owned).collect()
    };
    let stay = housed.keys().filter(|from| known.contains(**from));
    let stay: Vec<(&Path, Vec<String>)> = stay.map(|&from| (from, named(from))).collect();
    let moves: Vec<_> = housed.iter().map(|(&from, &to)| (from, to)).collect();
    albums.follow(&mut Moves::of(&moves));
    for (from, names) in stay {
        for name in names {
            albums.add(&name, [from]);
        }
    }
    albums
}

fn write_waiting(root: &Path, housed: &Housed<'_>, known: &HashSet<PathBuf>) -> io::Result<()> {
    let (failed, unread) = notes::revise(&notes::waiting(root), |waiting| {
        let failed = write_housed(root, waiting, housed);
        let stays = |path: &PathBuf| known.contains(path) || !housed.contains_key(path.as_path());
        waiting.retain(|(path, _), _| failed.is_some() || stays(path));
        failed
    });
    let unread = || unread.map(|unread| io::Error::other(unread.reason));
    failed.or_else(unread).map_or(Ok(()), Err)
}

/// Writes what waited beside the photos; why, if one fails.
fn write_housed(root: &Path, waiting: &Notes, housed: &Housed<'_>) -> Option<io::Error> {
    waiting.iter().find_map(|((path, copy), meta)| {
        write_meta_of(root, housed.get(path.as_path())?, *copy, meta).err()
    })
}
