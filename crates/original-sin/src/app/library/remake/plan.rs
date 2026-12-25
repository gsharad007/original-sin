//! Whether a file can be made again: whether what it was made from is all
//! found.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use sin_catalog::{Entry, Making, Original};
use sin_core::ContentHash;
use sin_library::Told;
use sin_video::slideshow;

use super::name_of;
use crate::app::library::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text;

const CLOSED: &str = "Open the library its originals are in first.";
pub(super) const DAMAGED: &str =
    "Part of how it was made cannot be read any more, so it cannot be made again as it was.";
const UNKNOWN: &str = "It was made in a way this version does not know.";

/// Work that makes a file again, and where what it makes goes.
pub(super) struct Plan {
    pub kind: Kind,
    pub total: usize,
    pub command: Cmd,
    pub place: String,
}

/// An original, and the file that holds the same bytes now.
pub(super) type Here<'a> = (&'a Original, &'a Entry);

/// A file and all it was made from, found.
pub(super) struct Again<'a> {
    pub root: &'a Path,
    pub file: &'a Path,
    pub told: &'a Told,
    pub from: Vec<Here<'a>>,
    pub music: Option<&'a Path>,
}

/// How a file was made, if all of that can still be read.
const fn whole(making: &Making) -> Result<&Making, &str> {
    if making.damaged { Err(DAMAGED) } else { Ok(making) }
}

impl Library {
    /// The work that makes the file again, by what it says and with the
    /// music it had, or why it cannot be.
    pub(super) fn plan(
        &self,
        (file, told): (&Path, &Told),
        music: Option<&Path>,
    ) -> Result<Plan, String> {
        let root = self.root.as_deref().ok_or(CLOSED)?;
        let (photos, heard) = slideshow::parts(whole(&told.making)?);
        let from = self.originals(photos)?;
        let again = Again { root, file, told, from, music };
        let unheard = heard.filter(|_| music.is_none()).map(|heard| unheard(&heard.name));
        unheard.map_or_else(|| again.plan().ok_or_else(|| UNKNOWN.to_owned()), Err)
    }

    /// Each original with the file that holds its bytes now, or which of them
    /// are not here.
    fn originals<'a>(&'a self, originals: &'a [Original]) -> Result<Vec<Here<'a>>, String> {
        let here = self.holding(originals);
        let found = |one: &'a Original| Some((one, held(one, here.get(&one.content)?)?));
        let missing: Vec<&str> =
            originals.iter().filter(|one| found(one).is_none()).map(|one| &*one.name).collect();
        let here = originals.iter().filter_map(found).collect();
        if missing.is_empty() { Ok(here) } else { Err(gone(&missing)) }
    }

    /// The files that hold the same bytes as these, but for those on a disk
    /// that is not plugged in.
    fn holding(&self, originals: &[Original]) -> HashMap<ContentHash, Vec<&Entry>> {
        let wanted: HashSet<ContentHash> = originals.iter().map(|one| one.content).collect();
        let entries = self.catalog.entries().iter();
        let holding = entries.filter(|entry| wanted.contains(&entry.facts.content));
        let mut here: HashMap<_, Vec<&Entry>> = HashMap::new();
        for entry in holding.filter(|entry| !self.is_away(entry.path())) {
            here.entry(entry.facts.content).or_default().push(entry);
        }
        here
    }
}

/// Which of the files that hold the original's bytes it is: the one still
/// called the same, or any of them, as they are all alike.
fn held<'a>(one: &Original, here: &[&'a Entry]) -> Option<&'a Entry> {
    let same = here.iter().find(|entry| name_of(entry.path()) == one.name);
    same.or_else(|| here.first()).copied()
}

fn unheard(name: &str) -> String {
    format!("It was made with music, {name}, which is to be found too.")
}

/// Says which originals are not here: the first few by name.
fn gone(missing: &[&str]) -> String {
    const NAMED: usize = 3;
    let names = missing.iter().take(NAMED).copied().collect::<Vec<_>>().join(", ");
    let more = missing.len().saturating_sub(NAMED);
    let more = if more > 0 { format!(" and {} more", text::count(more)) } else { String::new() };
    format!(
        "Not in this library now: {names}{more}. Plug in the disk or add the folder with the \
            unchanged originals, then try again."
    )
}
