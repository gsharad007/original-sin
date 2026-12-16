use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;

use sin_core::{Facts, Judgement, Roots};

use crate::cache::{Cache, file_for};
use crate::cancel::{Cancel, Cancelled};
use crate::deepen::{Looker, deepen};
use crate::ledger::Ledger;
use crate::listing::{Listing, list};
use crate::progress::{Phase, Progress, Report};
use crate::read::{Read, Side, Source};
use crate::unreadable::Unreadable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thoroughness {
    Quick,
    Deep,
}

#[derive(Clone, Debug)]
pub struct ScanOptions {
    pub depth: Thoroughness,
    pub cache_folder: Option<PathBuf>,
}

impl ScanOptions {
    #[must_use]
    pub const fn new(depth: Thoroughness) -> Self {
        Self { depth, cache_folder: None }
    }
}

#[derive(Debug)]
pub struct Scan {
    pub library: Vec<Facts>,
    pub takeout: Vec<Facts>,
    pub judgements: Vec<Judgement>,
    pub unreadable: Vec<Unreadable>,
}

pub(crate) struct Listed {
    pub(crate) listing: Listing,
    pub(crate) cache: Cache,
    cache_file: Option<PathBuf>,
}

impl Listed {
    pub(crate) fn open(root: &Path, cache_folder: Option<&Path>) -> Self {
        let cache_file = cache_folder.map(|folder| file_for(folder, root));
        Self { listing: list(root), cache: Cache::load(cache_file.as_deref()), cache_file }
    }

    pub(crate) fn remember(&self, facts: &[Facts]) {
        if let Some(file) = &self.cache_file {
            drop(Cache::remembering(&self.listing.media, facts).save(file));
        }
    }
}

/// Compares the Takeout with the library and says what to do with each file.
///
/// # Errors
///
/// Fails only when the scan is cancelled.
pub fn scan(
    roots: &Roots,
    options: &ScanOptions,
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<Scan, Cancelled> {
    report(Progress { phase: Phase::Listing, done: 0, total: 0 });
    let folder = options.cache_folder.as_deref();
    let (library, takeout) = rayon::join(
        || Listed::open(roots.library().path(), folder),
        || Listed::open(roots.takeout().path(), folder),
    );
    let (mut library_read, mut takeout_read) =
        read_both(roots, (&library, &takeout), cancel, report)?;
    let ledger = Ledger::load(roots.library().path());
    library_read.facts.iter_mut().for_each(|f| f.aliases = ledger.sources_of(&f.content));
    let facts = (library_read.facts.as_mut_slice(), takeout_read.facts.as_mut_slice());
    let judgements = compare(facts, (roots, options.depth), cancel, report)?;
    library.remember(&library_read.facts);
    takeout.remember(&takeout_read.facts);
    let unreadable = unreadable_of(
        (library.listing, takeout.listing),
        (library_read.unreadable, takeout_read.unreadable),
    );
    Ok(Scan { library: library_read.facts, takeout: takeout_read.facts, judgements, unreadable })
}

fn read_both(
    roots: &Roots,
    (library, takeout): (&Listed, &Listed),
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<(Read, Read), Cancelled> {
    let library_source = Source {
        phase: Phase::ReadingLibrary,
        side: Side::Library,
        root: roots.library().path(),
        listing: &library.listing,
        cache: &library.cache,
    };
    let takeout_source = Source {
        phase: Phase::ReadingTakeout,
        side: Side::Takeout,
        root: roots.takeout().path(),
        listing: &takeout.listing,
        cache: &takeout.cache,
    };
    Ok((library_source.read(cancel, report)?, takeout_source.read(cancel, report)?))
}

fn compare(
    (library, takeout): (&mut [Facts], &mut [Facts]),
    (roots, depth): (&Roots, Thoroughness),
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<Vec<Judgement>, Cancelled> {
    report(Progress { phase: Phase::Comparing, done: 0, total: takeout.len() });
    let judgements = sin_core::judge(library, takeout);
    match depth {
        Thoroughness::Quick => Ok(judgements),
        Thoroughness::Deep => {
            let total = library.iter().chain(&*takeout).filter(|f| f.is_photo()).count();
            let looker = Looker { cancel, report, total, done: AtomicUsize::new(0) };
            deepen(roots, (library, takeout), judgements, &looker)
        }
    }
}

fn unreadable_of(
    listings: (Listing, Listing),
    reads: (Vec<Unreadable>, Vec<Unreadable>),
) -> Vec<Unreadable> {
    [listings.0.unreadable, listings.1.unreadable, reads.0, reads.1].concat()
}
