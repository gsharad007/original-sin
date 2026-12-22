use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::Facts;

use crate::cache::Cache;
use crate::cancel::{Cancel, Cancelled};
use crate::listing::{Item, Listing};
use crate::probe::{describe, hash_keep_and_sniff, keeps_in_memory, sniffs};
use crate::progress::{Phase, Progress, Report};
use crate::sidecar;
use crate::source::Opener;
use crate::unreadable::Unreadable;

pub(crate) struct Read {
    pub facts: Vec<Facts>,
    pub unreadable: Vec<Unreadable>,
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
    ) -> Result<Result<Facts, Unreadable>, Cancelled> {
        if cancel.is_requested() {
            return Err(Cancelled);
        }
        Ok(self
            .facts_of(opener, item)
            .map(|facts| self.finish(opener, item, facts))
            .map_err(|error| Unreadable::new(self.root.join(&item.relative), &error)))
    }

    fn facts_of(&self, opener: &mut Opener, item: &Item) -> std::io::Result<Facts> {
        if let Some(cached) = self.cache.lookup(item) {
            return Ok(cached);
        }
        let (content, kept, moov) = opener.read_with(self.root, &item.relative, |reader| {
            hash_keep_and_sniff(reader, keeps_in_memory(item), sniffs(item))
        })?;
        Ok(describe(item, self.cache.first(content), kept.as_deref(), moov.as_deref()))
    }

    fn finish(&self, opener: &mut Opener, item: &Item, mut facts: Facts) -> Facts {
        if self.side == Side::Library {
            return facts;
        }
        let found = self
            .listing
            .sidecar_of(item)
            .and_then(|json| opener.read_all(self.root, &json).ok())
            .map(|bytes| sidecar::parse(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        facts.utc = found.taken.or(facts.utc);
        facts.place = found.place;
        facts.caption = found.caption;
        facts.modified = item.modified;
        facts
    }
}

/// The files read and those that could not be, with each video that gave
/// only universal time put on a clock.
fn sorted(results: Vec<Result<Facts, Unreadable>>) -> Read {
    let (mut facts, unreadable) =
        results.into_iter().fold((vec![], vec![]), |(mut ok, mut bad), r| {
            r.map_or_else(|e| bad.push(e), |f| ok.push(f));
            (ok, bad)
        });
    crate::clocks::settle(&mut facts, &jiff::tz::TimeZone::system());
    Read { facts, unreadable }
}
