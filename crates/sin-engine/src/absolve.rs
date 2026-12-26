use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use sin_core::{CopyJob, Facts, Library, MediaKind, Root, Roots, Takeout};

use crate::cancel::Cancel;
use crate::listing::Item;
use crate::probe::{describe, hash_keep_and_sniff, keeps_in_memory, sniffs};
use crate::progress::{Phase, Progress, Report};
use crate::rewritten::Rewritten;
use crate::source::Opener;

mod partial;

use partial::{clear_left_behind, partial_name, publish, restore_time, write_stream};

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
pub type Keep<'a> = &'a dyn Fn(&CopyJob, &Facts) -> io::Result<bool>;

/// Copies each file from the Takeout into the library, byte for byte.
///
/// Each copy is read back and checked against what the scan saw. `keep` is
/// then given what the Takeout says of it, which never goes into the copy.
/// Each copy gets its name only once it is whole, so that nothing half made
/// is left when the work is cut off; what was not kept beside it by then
/// another import still brings.
/// It reports progress and stops when asked, or when the disk is full. A
/// photo an earlier version wrote into is known by its first hash.
pub fn absolve(
    roots: &Roots,
    (jobs, known, keep): (&[CopyJob], &Rewritten, Keep<'_>),
    cancel: &Cancel,
    report: Report<'_>,
) -> Vec<Outcome> {
    let mut opener = Opener::default();
    let copying = Copying { library: roots.library(), takeout: roots.takeout(), known, keep };
    copying.clear(jobs);
    let mut outcomes: Vec<Outcome> = Vec::new();
    for (job, done) in jobs.iter().zip(1..).take_while(|_| !cancel.is_requested()) {
        let result = copying.copy_one(job, &mut opener);
        report(Progress { phase: Phase::Copying, done, total: jobs.len() });
        outcomes.push(Outcome { job: job.clone(), result });
        if outcomes.last().is_some_and(Outcome::is_out_of_room) {
            break;
        }
    }
    outcomes
}

impl Outcome {
    /// Whether the disk was full: no other copy would fit either.
    #[must_use]
    pub fn is_out_of_room(&self) -> bool {
        let Err(CopyError::Io(why) | CopyError::Details(why)) = &self.result else { return false };
        matches!(why.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
    }
}

/// Where files are copied to and from, which an earlier version wrote into,
/// and what keeps what the Takeout says of them.
struct Copying<'a> {
    library: &'a Root<Library>,
    takeout: &'a Root<Takeout>,
    known: &'a Rewritten,
    keep: Keep<'a>,
}

impl Copying<'_> {
    /// Clears the folders copied to of what a crash left there.
    fn clear(&self, jobs: &[CopyJob]) {
        let folders: BTreeSet<&Path> = jobs.iter().filter_map(|job| job.to.parent()).collect();
        for folder in folders {
            clear_left_behind(&self.library.path().join(folder));
        }
    }

    fn copy_one(&self, job: &CopyJob, opener: &mut Opener) -> Result<Copied, CopyError> {
        let target = self.free_place(job)?;
        let partial = partial_name(&target);
        drop(fs::remove_file(&partial));
        let copied = self.make((job, &target), &partial, opener);
        drop(fs::remove_file(&partial));
        copied
    }

    /// Where the copy goes, in a folder that is there, and where nothing is.
    fn free_place(&self, job: &CopyJob) -> io::Result<PathBuf> {
        let target = self.library.path().join(&job.to);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        if fs::symlink_metadata(&target).is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(target)
    }

    /// Writes the copy as `partial`, checks it and gives it its name, then
    /// keeps what is said of it.
    fn make(
        &self,
        (job, target): (&CopyJob, &Path),
        partial: &Path,
        opener: &mut Opener,
    ) -> Result<Copied, CopyError> {
        opener.read_with(self.takeout.path(), &job.from, |r| write_stream(r, partial))?;
        let copy = self.verified(job, partial)?;
        restore_time(partial, job)?;
        publish(partial, target)?;
        let details_kept =
            if tells(job) { (self.keep)(job, &copy).map_err(CopyError::Details)? } else { false };
        Ok(Copied { details_kept })
    }

    /// What the copy says of itself, once its bytes are found to be the
    /// right ones. It is only read for that when the Takeout says something
    /// of it.
    fn verified(&self, job: &CopyJob, target: &Path) -> Result<Facts, CopyError> {
        let item = item_of(job);
        let told = tells(job).then_some(&item);
        let (keep, sniff) = (told.is_some_and(keeps_in_memory), told.is_some_and(sniffs));
        let (actual, kept, moov) = hash_keep_and_sniff(&mut File::open(target)?, keep, sniff)?;
        if self.known.first(actual) != job.content {
            return Err(CopyError::Mismatch);
        }
        Ok(describe(&item, job.content, kept.as_deref(), moov.as_deref()))
    }
}

/// Whether the Takeout says when or where the file was taken, or gives it
/// a caption.
const fn tells(job: &CopyJob) -> bool {
    job.taken.is_some() || job.place.is_some() || job.caption.is_some()
}

/// The copy, as a scan would list it.
fn item_of(job: &CopyJob) -> Item {
    let extension = job.to.extension().and_then(|e| e.to_str()).unwrap_or_default();
    Item {
        relative: job.to.clone(),
        kind: MediaKind::from_extension(extension).unwrap_or(MediaKind::Photo),
        folder: job.to.parent().map(PathBuf::from).unwrap_or_default(),
        bytes: job.bytes,
        modified: job.stamp,
        crc: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_full_disk_ends_the_copying() {
        let outcome = |result| Outcome { job: crate::fixture::job("a.jpg"), result };
        let io = |kind: io::ErrorKind| Err(CopyError::Io(kind.into()));
        assert!(outcome(io(io::ErrorKind::StorageFull)).is_out_of_room());
        assert!(outcome(io(io::ErrorKind::QuotaExceeded)).is_out_of_room());
        let details = CopyError::Details(io::ErrorKind::StorageFull.into());
        assert!(outcome(Err(details)).is_out_of_room());
        assert!(!outcome(io(io::ErrorKind::NotFound)).is_out_of_room());
        assert!(!outcome(Ok(Copied { details_kept: false })).is_out_of_room());
    }
}
