use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use sin_core::{CopyJob, Facts, Library, Root, Roots, Takeout};

use crate::cache::file_for;
use crate::cancel::Cancel;
use crate::index::copied;
use crate::listing::Item;
use crate::probe::{describe, hash_keep_and_sniff, keeps_in_memory, sniffs};
use crate::progress::{Phase, Progress, Report};
use crate::rewritten::Rewritten;
use crate::several::several;
use crate::source::Opener;
use crate::unfinished::{Unfinished, publish};
use crate::zipped::Archives;

mod disk;

use disk::{item_of, make_way, restore_time, write_stream};

/// The library's own folder, where what is being copied is on record.
const OWN_FOLDER: &str = ".original-sin";

/// Why one file could not be copied into the library.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    /// The file could not be read, written or checked.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The file read back differs from what the scan saw, so the copy was
    /// removed.
    #[error("copy differs from its source and was discarded")]
    Mismatch,
    /// The file was copied, but what the Takeout says of it could not be
    /// kept beside it.
    #[error("copied, but its date, place and caption could not be kept: {0}")]
    Details(io::Error),
}

/// A file copied into the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copied {
    /// Whether the time, place or caption the Takeout gives, which the file
    /// itself does not say, was kept beside it.
    pub details_kept: bool,
}

/// What became of one copy.
#[derive(Debug)]
pub struct Outcome {
    /// The copy asked for.
    pub job: CopyJob,
    /// The copy made, or why it failed.
    pub result: Result<Copied, CopyError>,
}

/// Keeps what the Takeout says of a file beside its copy, given what the
/// copy says of itself, and gives whether there was anything to keep.
pub type Keep<'a> = &'a (dyn Fn(&CopyJob, &Facts) -> io::Result<bool> + Sync);

/// Copies each file from the Takeout into the library, byte for byte, a few
/// at once.
///
/// Each copy is read back and checked against what the scan saw. `keep` is
/// then given what the Takeout says of it, which never goes into the copy.
/// Each copy gets its name only once it is whole, so that nothing half made
/// is left when the work is cut off; what was not kept beside it by then
/// another import still brings.
/// It reports progress and stops when asked, or when the disk is full. What
/// the copies say of themselves is kept in the folder `scans`, if any, as a
/// scan keeps it, so that the library need not read them again. A photo an
/// earlier version wrote into is known by its first hash.
pub fn absolve(
    roots: &Roots,
    (jobs, scans, keep): (&[CopyJob], Option<&Path>, Keep<'_>),
    cancel: &Cancel,
    report: Report<'_>,
) -> Vec<Outcome> {
    let (known, read) = (scans.map(Rewritten::load).unwrap_or_default(), Mutex::default());
    let outcomes =
        copied_all(roots, (jobs, Told { known: &known, keep, read: &read }), (cancel, report));
    let read = read.into_inner().unwrap_or_else(PoisonError::into_inner);
    // WHY: what could not be kept is only read again
    drop(scans.map(|scans| copied(&file_for(scans, roots.library().chosen()), &read)));
    outcomes
}

/// What is told of the copies.
#[derive(Clone, Copy)]
struct Told<'a> {
    known: &'a Rewritten,
    /// Keeps what the Takeout says of them.
    keep: Keep<'a>,
    /// Each as a scan would list it, and what it says of itself.
    read: &'a Mutex<Vec<(Item, Facts)>>,
}

fn copied_all(
    roots: &Roots,
    (jobs, told): (&[CopyJob], Told<'_>),
    (cancel, report): (&Cancel, Report<'_>),
) -> Vec<Outcome> {
    let (library, takeout) = (roots.library(), roots.takeout());
    let own = library.path().join(OWN_FOLDER);
    let unfinished = Unfinished::begun(library.path(), &own);
    let is_full = AtomicBool::new(false);
    let is_over = || cancel.is_requested() || is_full.load(Ordering::Relaxed);
    let tell = |done| report(Progress { phase: Phase::Copying, done, total: jobs.len() });
    let archives = Archives::default();
    let begin = || Copying {
        places: (library, takeout),
        told,
        unfinished: unfinished.beside(),
        opener: Opener::of(&archives),
    };
    several(jobs, (&is_over, &tell), begin, |copying, job| {
        let outcome = Outcome { job: job.clone(), result: copying.copy_one(job) };
        is_full.fetch_or(outcome.is_out_of_room(), Ordering::Relaxed);
        outcome
    })
}

impl Outcome {
    /// Whether the disk was full: no other copy would fit either.
    #[must_use]
    pub fn is_out_of_room(&self) -> bool {
        let Err(CopyError::Io(why) | CopyError::Details(why)) = &self.result else { return false };
        matches!(why.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
    }
}

/// Where one thread copies files to and from, and what is told of them.
struct Copying<'a> {
    places: (&'a Root<Library>, &'a Root<Takeout>),
    told: Told<'a>,
    unfinished: Unfinished,
    opener: Opener,
}

impl Copying<'_> {
    fn copy_one(&mut self, job: &CopyJob) -> Result<Copied, CopyError> {
        let target = self.places.0.path().join(&job.to);
        // WHY: that goes first, as it fails when the disk is gone, where no folder must be made in its place
        let partial = self.unfinished.name_for(&target)?;
        make_way(&target)?;
        let copied = self.make((job, &target), &partial);
        drop(fs::remove_file(&partial));
        copied
    }

    /// Writes the copy as `partial`, checks it and gives it its name, then
    /// keeps what is said of it.
    fn make(
        &mut self,
        (job, target): (&CopyJob, &Path),
        partial: &Path,
    ) -> Result<Copied, CopyError> {
        self.write(job, partial)?.sync_all()?;
        let copy = self.verified(job, partial)?;
        restore_time(partial, job)?;
        let item = item_of(job, &fs::metadata(partial)?);
        publish(partial, target)?;
        let is_kept = if tells(job) { (self.told.keep)(job, &copy) } else { Ok(false) };
        self.told.read.lock().unwrap_or_else(PoisonError::into_inner).push((item, copy));
        Ok(Copied { details_kept: is_kept.map_err(CopyError::Details)? })
    }

    /// Writes the bytes of the file from the Takeout as `partial`, not yet
    /// all on the disk.
    fn write(&mut self, job: &CopyJob, partial: &Path) -> io::Result<File> {
        let _turn = self.unfinished.turn();
        let from = self.places.1.path();
        self.opener.read_with(from, &job.from, |reader| write_stream(reader, partial))
    }

    /// What the copy says of itself, once its bytes are found to be the
    /// right ones.
    fn verified(&self, job: &CopyJob, target: &Path) -> Result<Facts, CopyError> {
        let mut file = File::open(target)?;
        let item = item_of(job, &file.metadata()?);
        let size = (item.bytes, keeps_in_memory(&item));
        let (actual, kept, moov) = hash_keep_and_sniff(&mut file, size, sniffs(&item))?;
        let is_right = self.told.known.first(actual) == job.content;
        let copy = || describe(&item, job.content, kept.as_deref(), moov.as_deref());
        is_right.then(copy).ok_or(CopyError::Mismatch)
    }
}

/// Whether the Takeout says when or where the file was taken, or gives it
/// a caption.
const fn tells(job: &CopyJob) -> bool {
    job.taken.is_some() || job.place.is_some() || job.caption.is_some()
}

#[cfg(test)]
mod tests;
