//! How one file of a backup compares with the library's.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use super::Way;
use super::homes::Homes;
use crate::Plan;
use crate::copying::{same_content, same_file};
use crate::rewrites::Rewrites;

/// How one file of the backup compares with the library's.
pub(super) enum Fate {
    Missing,
    Damaged,
    Changed,
    Same,
}

/// What comparing needs to know.
pub(super) struct Look<'a> {
    way: Way<'a>,
    pub(super) homes: Homes<'a>,
    rewrites: Rewrites,
    deep: bool,
    reading: Mutex<()>,
}

impl<'a> Look<'a> {
    pub(super) fn of(way: Way<'a>, deep: bool) -> Result<Self, String> {
        Ok(Self {
            homes: Homes::of(way)?,
            rewrites: rewrites(way),
            way,
            deep,
            reading: Mutex::new(()),
        })
    }

    /// How the backup's file compares, and its size.
    pub(super) fn at(&self, file: &Path) -> Result<(Fate, u64), String> {
        let (kept, home) = (self.way.backup.join(file), self.homes.of_file(file));
        let facts = fs::metadata(&kept).map_err(|e| e.to_string())?;
        let fate = match there(&home)? {
            Some(there) => self.beside((&kept, &facts), (&home, &there))?,
            None => Fate::Missing,
        };
        Ok((fate, facts.len()))
    }

    /// How two files that are both there compare. Those of one size but
    /// not of one time, as when copied by hand, are read to tell.
    fn beside(&self, kept: Copied<'_>, home: Copied<'_>) -> Result<Fate, String> {
        let alike = same_file(kept.1, home.1) && !self.rewrites.holds(home.0);
        let sized = kept.1.len() == home.1.len();
        if sized && ((alike && !self.deep) || self.is_same(kept.0, home.0)?) {
            return Ok(Fate::Same);
        }
        Ok(if alike { Fate::Damaged } else { Fate::Changed })
    }
}

impl Look<'_> {
    fn is_same(&self, kept: &Path, home: &Path) -> Result<bool, String> {
        let _turn = self.reading.lock().unwrap_or_else(PoisonError::into_inner);
        same_content(kept, home)
    }
}

/// What the system says of a file, or nothing when it is not there.
fn there(file: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::metadata(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        there => there.map(Some).map_err(|e| e.to_string()),
    }
}

/// A file, and what the system says of it.
type Copied<'a> = (&'a Path, &'a fs::Metadata);

/// The files an earlier version wrote into since their last backup, which
/// keep their times.
fn rewrites(way: Way<'_>) -> Rewrites {
    let Way { backup, library, scans, .. } = way;
    Rewrites::load(Plan { library, backup, stamp: "", deep: false, scans })
}
