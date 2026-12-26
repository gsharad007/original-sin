use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::{ContentHash, Facts};

use crate::beside;
use crate::cache::Cache;
use crate::cancel::{Cancel, Cancelled};
use crate::keepsakes::Note;
use crate::listing::{Item, Listing};
use crate::probe::{describe, hash_keep_and_sniff, keeps_in_memory, sniffs, start_of};
use crate::progress::{Phase, Progress, Report};
use crate::sidecar;
use crate::source::Opener;
use crate::unreadable::Unreadable;

pub(crate) struct Read {
    pub facts: Vec<Facts>,
    /// What the files beside a Takeout's photos say of them.
    pub notes: Vec<Note>,
    pub unreadable: Vec<Unreadable>,
}

impl Read {
    fn take(&mut self, result: Result<Known, Unreadable>) {
        match result {
            Ok((facts, note)) => {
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
            .map_init(Opener::default, one)
            .collect::<Result<_, _>>()?;
        Ok(sorted(results))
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
            .map(|facts| self.finish((opener, item), facts))
            .map_err(|error| Unreadable::new(self.root.join(&item.relative), &error)))
    }

    fn facts_of(&self, opener: &mut Opener, item: &Item) -> std::io::Result<Facts> {
        if let Some(cached) = self.cache.lookup(item) {
            return Ok(self.with_details(opener, item, cached));
        }
        let (content, kept, moov) = opener.read_with(self.root, &item.relative, |reader| {
            hash_keep_and_sniff(reader, keeps_in_memory(item), sniffs(item))
        })?;
        Ok(describe(item, self.cache.first(content), kept.as_deref(), moov.as_deref()))
    }

    /// What was kept of a photo with what an older version did not read of
    /// it, read from the photo now.
    fn with_details(&self, opener: &mut Opener, item: &Item, kept: Facts) -> Facts {
        if !self.cache.lacks_details(item) {
            return kept;
        }
        let start = opener.read_with(self.root, &item.relative, start_of);
        // WHY: a photo that cannot be read now is still shown with all that is known
        let Ok(start) = start else { return kept };
        let found = describe(item, kept.content, Some(&start), None);
        completed(kept, found)
    }

    fn finish(&self, (opener, item): (&mut Opener, &Item), facts: Facts) -> Known {
        if self.side == Side::Library {
            return (facts, None);
        }
        let Some((file, text)) = self.beside(opener, item) else {
            return (dated(facts, item, None), None);
        };
        let note = noted(item, facts.content, (file, &text));
        (dated(facts, item, Some(&text)), Some(note))
    }

    /// The file about this one, and what it says.
    fn beside(&self, opener: &mut Opener, item: &Item) -> Option<(PathBuf, String)> {
        let file = self.listing.sidecar_of(item)?;
        let text = opener.read_all(self.root, &file).ok()?;
        Some((file, String::from_utf8_lossy(&text).into_owned()))
    }
}

fn noted(item: &Item, content: ContentHash, (file, text): (PathBuf, &str)) -> Note {
    let (photo, folder) = (item.relative.clone(), item.folder.clone());
    Note { photo, folder, content, file, told: beside::told(text) }
}

/// What was kept of a photo, with what is found in it now where nothing
/// was known.
fn completed(kept: Facts, found: Facts) -> Facts {
    Facts {
        local: kept.local.or(found.local),
        fraction: kept.fraction.or(found.fraction),
        utc: kept.utc.or(found.utc),
        shape: found.shape.or(kept.shape),
        camera: found.camera.or(kept.camera),
        place: kept.place.or(found.place),
        said: kept.said.or(found.said),
        shot: found.shot,
        clip: found.clip,
        cut_short: found.cut_short,
        ..kept
    }
}

/// The facts of a Takeout file with what the file beside it says.
fn dated(facts: Facts, item: &Item, beside: Option<&str>) -> Facts {
    let found = beside.map(sidecar::parse).unwrap_or_default();
    Facts {
        utc: found.taken.or(facts.utc),
        place: found.place,
        caption: found.caption,
        modified: item.modified,
        ..facts
    }
}

/// What was read of a file, and what the file beside it says.
type Known = (Facts, Option<Note>);

/// The files read and those that could not be, with each video that gave
/// only universal time put on a clock.
fn sorted(results: Vec<Result<Known, Unreadable>>) -> Read {
    let mut read = Read { facts: vec![], notes: vec![], unreadable: vec![] };
    for result in results {
        read.take(result);
    }
    crate::clocks::settle(&mut read.facts, &jiff::tz::TimeZone::system());
    read
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, MediaKind};

    use super::*;

    #[test]
    fn what_was_kept_of_a_photo_is_completed_with_what_is_found_now() {
        let bare =
            || Facts::bare("a.jpg".into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]));
        let clip = Some(ContentHash::from_bytes([2; 32]));
        let all = completed(bare(), Facts { clip, cut_short: true, ..bare() });
        assert_eq!((all.clip, all.cut_short), (clip, true));
    }
}
