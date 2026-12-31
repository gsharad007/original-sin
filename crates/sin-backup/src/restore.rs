//! Bringing a library, or what is missing from it, back from its backup.
//!
//! The two are compared first, which changes nothing. Then the files asked
//! for are copied back, each read again and compared by hash before it
//! counts. Whatever is in the way is moved to
//! `.original-sin/replaced/<when>/` in the library, never deleted.

use std::path::{Path, PathBuf};

use sin_engine::Unfinished;

use crate::copying::{add, free_place, renew};
use crate::{OWN_FOLDER, Summary, Watched, each, library_files};

mod homes;
mod look;

use homes::Homes;
pub use homes::housed;
use look::{Fate, Look};

/// Where a library keeps the files that restored ones took the place of.
pub const KEPT_FOLDER: &str = ".original-sin/replaced";

/// The library's own records, which its backup holds too.
const RECORDS: &str = ".original-sin";

/// What to bring back, and where to.
#[derive(Clone, Copy, Debug)]
pub struct Way<'a> {
    /// The folder the backup is in.
    pub backup: &'a Path,
    /// The library's folder, empty for one to be made anew.
    pub library: &'a Path,
    /// The folders added to the library from elsewhere.
    pub others: &'a [PathBuf],
    /// The scan cache, which says which files an earlier version wrote into, if any.
    pub scans: Option<&'a Path>,
}

/// Files of the backup that compare alike with the library's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lot {
    /// Each file's path in the backup.
    pub files: Vec<PathBuf>,
    /// Their size together, in the backup.
    pub bytes: u64,
}

impl Lot {
    fn add(&mut self, file: PathBuf, bytes: u64) {
        self.files.push(file);
        self.bytes += bytes;
    }
}

/// Files of the backup to bring back, each by its path there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    /// Those the library lacked. One that is there by now stays as it is.
    pub missing: Vec<PathBuf>,
    /// Those to take the place of the library's own, which are kept aside.
    pub replacing: Vec<PathBuf>,
}

/// How a library differs from its backup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// In the backup alone.
    pub missing: Lot,
    /// Of the same size and time in both, yet not the same: one of the two
    /// went bad. Only looked for when every file is read.
    pub damaged: Lot,
    /// Changed in the library, or in the backup, since they were alike.
    pub changed: Lot,
    /// How many are the same in both.
    pub same: usize,
    /// What could not be read, with why.
    pub unread: Vec<(PathBuf, String)>,
    /// Added folders that are not there, whose files go in the library.
    pub away: Vec<PathBuf>,
    /// Whether the folder looks like a backup made by this app.
    pub known: bool,
}

/// Compares the backup with the library, changing neither; nothing if it
/// was stopped. Deep reads every file, to find those that went bad.
///
/// # Errors
///
/// Fails with the reason when one of the folders is refused.
pub fn compare(way: Way<'_>, deep: bool, watched: Watched<'_>) -> Result<Option<Found>, String> {
    let look = Look::of(way, deep)?;
    let (files, unread) = held(way.backup);
    let (away, known) = (look.homes.away.clone(), is_known(way.backup));
    let mut found = Found { unread, away, known, ..Found::default() };
    let fates = each(&files, watched, || (), |(), file| look.at(file));
    let all = fates.len() == files.len();
    fates.into_iter().zip(files).for_each(|(fate, file)| found.count(fate, file));
    Ok(all.then_some(found))
}

/// What the backup holds but for its own folder, and what of it could not
/// be listed.
fn held(backup: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let (mut files, unlisted) = library_files(backup);
    files.retain(|file| !file.starts_with(OWN_FOLDER));
    (files, unlisted)
}

fn is_known(backup: &Path) -> bool {
    [OWN_FOLDER, RECORDS].iter().any(|own| backup.join(own).is_dir())
}

impl Found {
    fn count(&mut self, fate: Result<(Fate, u64), String>, file: PathBuf) {
        match fate {
            Ok((Fate::Missing, bytes)) => self.missing.add(file, bytes),
            Ok((Fate::Damaged, bytes)) => self.damaged.add(file, bytes),
            Ok((Fate::Changed, bytes)) => self.changed.add(file, bytes),
            Ok((Fate::Same, _)) => self.same += 1,
            Err(why) => self.unread.push((file, why)),
        }
    }
}

/// Copies these files of the backup to where they belong, until done or
/// stopped, keeping what was in their way aside in a folder named by
/// `stamp`.
///
/// # Errors
///
/// Fails with the reason when one of the folders is refused.
pub fn bring_back(
    way: Way<'_>,
    (order, stamp): (&Order, &str),
    watched: Watched<'_>,
) -> Result<Summary, String> {
    let homes = Homes::of(way)?;
    let unfinished = Unfinished::begun(way.library, &way.library.join(RECORDS));
    let back = |unfinished: &mut Unfinished, (file, is_missing): &(&PathBuf, bool)| {
        let (from, to) = (way.backup.join(file), homes.of_file(file));
        let kept = || free_place(&way.library.join(KEPT_FOLDER), stamp, file);
        if *is_missing {
            add((&from, &to), unfinished)
        } else {
            renew((&from, &to), (true, unfinished), kept)
        }
    };
    let missing = order.missing.iter().map(|file| (file, true));
    let files = missing.chain(order.replacing.iter().map(|file| (file, false)));
    let files: Vec<(&PathBuf, bool)> = files.collect();
    let done = each(&files, watched, || unfinished.beside(), back);
    let mut summary = Summary { stopped: done.len() < files.len(), ..Summary::default() };
    files.into_iter().zip(done).for_each(|((file, _), what)| summary.count(file.clone(), what));
    Ok(summary)
}

#[cfg(test)]
mod tests;
