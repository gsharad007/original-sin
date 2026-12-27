//! Photos sent from the devices at home, waiting to be imported.
//!
//! They go into a folder of their own under names of their own, and never
//! in the place of another file.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use sin_core::{ContentHash, MediaKind};

use crate::clock;

mod part;
use part::{Part, settle};

/// The most a file may hold.
const MOST: u64 = 64 * 1024 * 1024 * 1024;
/// What a file is called until all of it is there.
const PART: &str = "part";
/// How long after it was last written to a file is taken not to arrive any
/// more. Until then it may be on its way in through a door shut since.
const GIVEN_UP: Duration = Duration::from_hours(24);
/// The longest name that is kept.
const NAME: usize = 120;

/// A file as the device sends it.
pub(crate) struct Sent<'a> {
    pub(crate) name: &'a str,
    pub(crate) length: u64,
    /// When it was last changed, in milliseconds since 1970.
    pub(crate) changed: Option<u64>,
    /// What it holds, and whatever follows.
    pub(crate) body: &'a mut dyn Read,
}

/// What became of a file that was sent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// It waits to be imported.
    Waiting,
    /// It waits already, or is in the library.
    Known,
}

/// Why a file was not taken.
#[derive(Debug)]
pub(crate) enum Refused {
    /// It is neither a photo nor a video this app knows, empty or too large.
    Unfit,
    /// It did not all arrive, or could not be written.
    Failed(io::Error),
}

impl From<io::Error> for Refused {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

pub(crate) struct Inbox {
    folder: PathBuf,
    /// What waited already when it was opened, with the size of each. Only
    /// one of the size of a photo sent is read, to see whether it is that.
    before: Vec<(u64, PathBuf)>,
    /// What waits, by its contents.
    waiting: Mutex<HashMap<ContentHash, PathBuf>>,
}

impl Inbox {
    /// The inbox in this folder, without what never arrived whole.
    pub(crate) fn new(folder: PathBuf) -> Self {
        let parts = files(&folder).filter(|path| path.extension().is_some_and(|e| e == PART));
        for part in parts.filter(|part| is_given_up(part)) {
            drop(fs::remove_file(part));
        }
        let sized = |path: PathBuf| Some((fs::metadata(&path).ok()?.len(), path));
        let before = whole(&folder).filter_map(sized).collect();
        Self { folder, before, waiting: Mutex::default() }
    }

    /// Takes in what is sent, unless `known` says it is in the library or
    /// it waits already.
    pub(crate) fn take(
        &self,
        sent: Sent<'_>,
        known: impl Fn(ContentHash) -> bool,
    ) -> Result<Taken, Refused> {
        let name =
            name(sent.name).filter(|_| (1..=MOST).contains(&sent.length)).ok_or(Refused::Unfit)?;
        let (mut part, length) = (self.part()?, sent.length);
        let content = part.write(sent)?;
        let is_known = known(content) || self.waits(content) || self.waited(length, content);
        let taken = if is_known { Taken::Known } else { self.keep((part, content), &name)? };
        Ok(taken)
    }

    /// Where the next file goes until all of it is there: under a name no
    /// other has, not even one that arrives in another inbox here.
    fn part(&self) -> io::Result<Part> {
        fs::create_dir_all(&self.folder)?;
        Part::new(&self.folder, &format!("arriving.{PART}"))
    }

    fn waits(&self, content: ContentHash) -> bool {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.get(&content).is_some_and(|path| path.exists())
    }

    /// Whether it waited already when the inbox was opened.
    fn waited(&self, length: u64, content: ContentHash) -> bool {
        let mut alike = self.before.iter().filter(|(size, _)| *size == length);
        alike.any(|(_, path)| part::held_by(path).is_ok_and(|held| held == content))
    }

    /// Gives a file that has all arrived its own name.
    fn keep(&self, (part, content): (Part, ContentHash), name: &str) -> io::Result<Taken> {
        let place = part.settle(&self.folder, name)?;
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let _before = waiting.insert(content, place);
        drop(waiting);
        Ok(Taken::Waiting)
    }
}

/// The name a file is kept under, if it is one of a photo or a video.
fn name(sent: &str) -> Option<String> {
    let last = sent.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe = sin_cloud::drive::safe_name(last);
    let (stem, extension) = safe.rsplit_once('.')?;
    let _known = MediaKind::from_extension(extension)?;
    let stem: String = stem.trim_start_matches('.').chars().take(NAME).collect();
    let stem = if stem.is_empty() { "photo" } else { &stem };
    Some(format!("{stem}.{extension}"))
}

fn is_given_up(part: &Path) -> bool {
    let written = fs::metadata(part).and_then(|data| data.modified());
    let since = written.ok().and_then(|at| clock::now().duration_since(at).ok());
    since.is_some_and(|since| since > GIVEN_UP)
}

fn files(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).filter(|path| path.is_file())
}

/// The photos in the folder that have all arrived. An empty file only holds
/// the name for one about to move there.
fn whole(folder: &Path) -> impl Iterator<Item = PathBuf> {
    files(folder).filter(|path| {
        let extension = path.extension().and_then(|extension| extension.to_str());
        let is_known = extension.and_then(MediaKind::from_extension).is_some();
        is_known && fs::metadata(path).is_ok_and(|data| data.len() > 0)
    })
}

/// How many photos wait in the folder.
#[must_use]
pub fn waiting(folder: &Path) -> usize {
    whole(folder).count()
}

/// Moves the photos that wait into another folder, to be imported from
/// there while more arrive.
///
/// # Errors
///
/// Fails when one cannot be moved.
pub fn take(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    whole(from).try_for_each(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        settle(&path, to, &name).map(drop)
    })
}

#[cfg(test)]
mod tests;
