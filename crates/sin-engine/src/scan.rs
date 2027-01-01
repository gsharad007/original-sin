use std::path::PathBuf;

use sin_core::{Facts, Judgement, Keepsakes, Root, Roots};

use crate::cache::file_for;
use crate::cancel::{Cancel, Cancelled};
use crate::deepen::Look;
use crate::keepsakes::gather;
use crate::ledger::Ledger;
use crate::listed::Listed;
use crate::listing::Listing;
use crate::progress::{Phase, Progress, Report};
use crate::read::{Read, Reuse, Side, Source};
use crate::unreadable::Unreadable;
use crate::visual::{Decode, plain};
use crate::zipped::Archives;

/// How hard a scan looks for copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thoroughness {
    /// Compares files by their bytes, times and cameras, and looks only at
    /// pairs of photos taken at the same moment.
    Quick,
    /// Also compares the pictures of files still undecided, to find resized,
    /// recompressed and rotated copies.
    Deep,
}

/// How to scan.
#[derive(Clone, Debug)]
pub struct ScanOptions {
    /// How hard to look for copies.
    pub depth: Thoroughness,
    /// Where to keep what was read, to skip unchanged files next time; none
    /// keeps nothing.
    pub cache_folder: Option<PathBuf>,
    /// Opens the pictures to compare.
    pub decode: Decode,
    /// Whether to read every file again, changed or not.
    pub again: bool,
    /// The only files of the Takeout's folder to take, by their names there,
    /// such as the zips of one export; none takes all of it.
    pub only: Vec<PathBuf>,
}

impl ScanOptions {
    /// Options of the given thoroughness that keep nothing between scans and
    /// open pictures of everyday kinds.
    #[must_use]
    pub const fn new(depth: Thoroughness) -> Self {
        Self { depth, cache_folder: None, decode: plain, again: false, only: Vec::new() }
    }
}

/// What a scan found.
#[derive(Debug, Default)]
pub struct Scan {
    /// The facts of each file in the library.
    pub library: Vec<Facts>,
    /// The facts of each file in the Takeout.
    pub takeout: Vec<Facts>,
    /// The verdict on each Takeout file.
    pub judgements: Vec<Judgement>,
    /// The files that could not be read, and why.
    pub unreadable: Vec<Unreadable>,
    /// The albums, people and favourites the Takeout tells of. What the
    /// library already knows of them is for the caller to fill in.
    pub keepsakes: Keepsakes,
    /// How much was known from earlier scans.
    pub reuse: Reuse,
    /// Why what was read could not be kept for next time, if it could not.
    pub unkept: Option<String>,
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
    let (library, mut takeout) = listed(roots, options);
    takeout.listing.media.retain(|item| item.bytes > 0);
    let (mut library_read, mut takeout_read) =
        read_both((roots, options), (&library, &takeout), cancel, report)?;
    let ledger = Ledger::load(roots.library().path());
    library_read.facts.iter_mut().for_each(|f| f.aliases = ledger.sources_of(&f.content));
    let facts = (library_read.facts.as_mut_slice(), takeout_read.facts.as_mut_slice());
    let archives = &takeout.listing.archives;
    let judgements = compare(facts, (roots, options, archives), cancel, report)?;
    let unkept = [library.remember(&library_read.facts), takeout.remember(&takeout_read.facts)];
    let unkept = unkept.into_iter().flatten().next();
    let reuse = std::mem::take(&mut library_read.reuse).with(takeout_read.reuse.clone());
    let brought = gather(roots.takeout().path(), &takeout.listing, &takeout_read);
    let keepsakes = Keepsakes { brought, ..Keepsakes::default() };
    let listings = (library.listing, takeout.listing);
    let reads = (library_read.unreadable, takeout_read.unreadable);
    let unreadable = unreadable_of(listings, reads);
    let (library, takeout) = (library_read.facts, takeout_read.facts);
    Ok(Scan { library, takeout, judgements, unreadable, keepsakes, reuse, unkept })
}

/// What is in both folders.
fn listed(roots: &Roots, options: &ScanOptions) -> (Listed, Listed) {
    let (library, takeout) = (roots.library(), roots.takeout());
    rayon::join(|| in_one(library, options, &[]), || in_one(takeout, options, &options.only))
}

fn in_one<Side>(root: &Root<Side>, options: &ScanOptions, only: &[PathBuf]) -> Listed {
    let kept = options.cache_folder.as_deref().map(|folder| file_for(folder, root.chosen()));
    Listed::only(root.path(), kept, only).telling_empty(root.path())
}

fn read_both(
    (roots, options): (&Roots, &ScanOptions),
    (library, takeout): (&Listed, &Listed),
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<(Read, Read), Cancelled> {
    // WHY: a deep scan looks at the whole library, which on a slow disk takes as long to read again
    let look = (options.depth == Thoroughness::Deep).then_some(options.decode);
    let library_source = Source {
        phase: Phase::ReadingLibrary,
        side: Side::Library,
        root: roots.library().path(),
        listing: &library.listing,
        cache: &library.cache,
        again: options.again,
        look,
    };
    let takeout_source = Source {
        phase: Phase::ReadingTakeout,
        side: Side::Takeout,
        root: roots.takeout().path(),
        listing: &takeout.listing,
        cache: &takeout.cache,
        again: options.again,
        look: None,
    };
    Ok((library_source.read(cancel, report)?, takeout_source.read(cancel, report)?))
}

fn compare(
    both: (&mut [Facts], &mut [Facts]),
    (roots, options, archives): (&Roots, &ScanOptions, &Archives),
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<Vec<Judgement>, Cancelled> {
    report(Progress { phase: Phase::Comparing, done: 0, total: both.1.len() });
    let look = Look { roots, archives, decode: options.decode, cancel, report };
    look.compare(both, options.depth)
}

fn unreadable_of(
    listings: (Listing, Listing),
    reads: (Vec<Unreadable>, Vec<Unreadable>),
) -> Vec<Unreadable> {
    [listings.0.unreadable, listings.1.unreadable, reads.0, reads.1].concat()
}
