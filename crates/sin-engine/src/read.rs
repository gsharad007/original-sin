use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use jiff::tz::TimeZone;
use rayon::prelude::*;
use sin_core::Facts;

use crate::beside;
use crate::cache::Cache;
use crate::cancel::{Cancel, Cancelled};
use crate::keepsakes::Note;
use crate::listing::{Item, Listing};
use crate::probe::{describe, hash_keep_and_sniff, keeps_in_memory, sniffs, start_of};
use crate::progress::{Phase, Progress, Report};
use crate::source::Opener;
use crate::unreadable::Unreadable;
use crate::visual::{Decode, visual_hash_of};

mod kept;
mod reuse;
mod told;

use kept::{completed, unmixed, untold};
use reuse::How;
pub use reuse::Reuse;
use told::{Found, noted, told};

pub(crate) struct Read {
    pub facts: Vec<Facts>,
    /// What the files beside a Takeout's photos say of them.
    pub notes: Vec<Note>,
    pub unreadable: Vec<Unreadable>,
    pub reuse: Reuse,
}

impl Read {
    fn take(&mut self, result: Result<Known, Unreadable>) {
        match result {
            Ok(Known { facts, note, how }) => {
                self.reuse.take(&facts, how);
                self.facts.push(facts);
                self.notes.extend(note);
            }
            Err(error) => self.unreadable.push(error),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Library,
    Takeout,
}

pub(crate) struct Source<'a> {
    pub phase: Phase,
    pub side: Side,
    pub root: &'a Path,
    pub listing: &'a Listing,
    pub cache: &'a Cache,
    /// Whether to read every file again, known or not.
    pub again: bool,
    /// Opens the pictures, to note what each photo that is read looks like.
    pub look: Option<Decode>,
}

impl Source<'_> {
    pub(crate) fn read(&self, cancel: &Cancel, report: Report<'_>) -> Result<Read, Cancelled> {
        let done = AtomicUsize::new(0);
        let total = self.listing.media.len();
        let one = |opener: &mut Opener, item: &Item| {
            let facts = self.read_one(opener, item, cancel)?;
            let count = done.fetch_add(1, Ordering::Relaxed) + 1;
            report(Progress { phase: self.phase, done: count, total });
            Ok(facts)
        };
        let results: Vec<_> = self
            .listing
            .media
            .par_iter()
            .map_init(|| Opener::of(&self.listing.archives), one)
            .collect::<Result<_, _>>()?;
        let mut read = sorted(results);
        if self.side == Side::Takeout {
            crate::named::settle(&mut read.facts, &TimeZone::system());
        }
        Ok(read)
    }

    fn read_one(
        &self,
        opener: &mut Opener,
        item: &Item,
        cancel: &Cancel,
    ) -> Result<Result<Known, Unreadable>, Cancelled> {
        if cancel.is_requested() {
            return Err(Cancelled);
        }
        Ok(self
            .facts_of(opener, item)
            .map(|(facts, how)| self.finish((opener, item), (facts, how)))
            .map_err(|error| Unreadable::new(self.root.join(&item.relative), &error)))
    }

    /// The facts of a file, from an earlier scan if it is as it was then.
    fn facts_of(&self, opener: &mut Opener, item: &Item) -> std::io::Result<(Facts, How)> {
        let kept = self.cache.lookup(item);
        if let Some(kept) = kept.as_ref().filter(|_| !self.again) {
            return Ok((self.with_details(opener, item, kept.clone()), How::Kept));
        }
        let found = self.read_whole(opener, item)?;
        Ok(match kept {
            Some(kept) if kept.content == found.content => {
                (Facts { visual: found.visual.or(kept.visual), ..found }, How::Read)
            }
            Some(_) => (found, How::Altered),
            None => (found, How::Read),
        })
    }

    fn read_whole(&self, opener: &mut Opener, item: &Item) -> std::io::Result<Facts> {
        let (content, kept, moov) = opener.read_with(self.root, &item.relative, |reader| {
            hash_keep_and_sniff(reader, (item.bytes, keeps_in_memory(item)), sniffs(item))
        })?;
        let picture = self.look.zip(kept.as_deref());
        let picture = picture.and_then(|(decode, bytes)| decode(bytes, &item.relative));
        let visual = picture.as_ref().map(visual_hash_of);
        let found = describe(item, self.cache.first(content), kept.as_deref(), moov.as_deref());
        Ok(Facts { visual, ..found })
    }

    /// What was kept of a photo with what an older version did not read of
    /// it, read from the photo now.
    fn with_details(&self, opener: &mut Opener, item: &Item, kept: Facts) -> Facts {
        let is_mixed = self.side == Side::Takeout && self.cache.is_mixed();
        let kept = if is_mixed { unmixed(kept) } else { kept };
        let is_read_again = self.cache.lacks_details(item) || (is_mixed && kept.is_photo());
        if !is_read_again {
            return kept;
        }
        let start = opener.read_with(self.root, &item.relative, start_of);
        // WHY: a photo that cannot be read now is still shown with all that is known
        let Ok(start) = start else { return kept };
        let found = describe(item, kept.content, Some(&start), None);
        completed(kept, found)
    }

    fn finish(&self, (opener, item): (&mut Opener, &Item), (facts, how): (Facts, How)) -> Known {
        if self.side == Side::Library {
            return Known { facts, note: None, how };
        }
        let beside = self.beside(opener, item);
        let content = facts.content;
        let facts = told(facts, item, beside.as_ref());
        let note = beside.and_then(|found| noted(item, content, found));
        Known { facts: if self.cache.is_mixed() { untold(facts) } else { facts }, note, how }
    }

    /// The file about this one, or about the picture it is the clip of.
    fn beside(&self, opener: &mut Opener, item: &Item) -> Option<Found> {
        let mut read = |file: PathBuf, is_own| {
            let text = opener.read_all(self.root, &file).ok()?;
            Some(Found { file, text: String::from_utf8_lossy(&text).into_owned(), is_own })
        };
        if let Some(file) = self.listing.sidecar_of(item) {
            return read(file, true);
        }
        let untitled = self.listing.untitled_sidecar_of(item).and_then(|file| read(file, true));
        let own = untitled.filter(|found| beside::tells_of(&found.text, &item.relative));
        own.or_else(|| read(self.listing.pictures_sidecar_of(item)?, false))
    }
}

/// What was read of a file, and what the file beside it says.
struct Known {
    facts: Facts,
    note: Option<Note>,
    how: How,
}

/// The files read and those that could not be, with each video that gave
/// only universal time put on a clock.
fn sorted(results: Vec<Result<Known, Unreadable>>) -> Read {
    let mut read =
        Read { facts: vec![], notes: vec![], unreadable: vec![], reuse: Reuse::default() };
    for result in results {
        read.take(result);
    }
    crate::clocks::settle(&mut read.facts, &TimeZone::system());
    read
}
