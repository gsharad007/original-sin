use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sin_core::{CopyJob, Facts, Library, MediaKind, Root, Roots, Takeout};

use crate::cancel::Cancel;
use crate::listing::Item;
use crate::probe::{describe, hash_keep_and_sniff, keeps_in_memory, sniffs};
use crate::progress::{Phase, Progress, Report};
use crate::rewritten::Rewritten;
use crate::source::Opener;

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
/// It reports progress and stops when asked. A photo an earlier version
/// wrote into, as `known` tells, is known by its first hash and holds other
/// bytes.
pub fn absolve(
    roots: &Roots,
    (jobs, known, keep): (&[CopyJob], &Rewritten, Keep<'_>),
    cancel: &Cancel,
    report: Report<'_>,
) -> Vec<Outcome> {
    let mut opener = Opener::default();
    let copying = Copying { library: roots.library(), takeout: roots.takeout(), known, keep };
    jobs.iter()
        .enumerate()
        .take_while(|_| !cancel.is_requested())
        .map(|(index, job)| {
            let result = copying.copy_one(job, &mut opener);
            report(Progress { phase: Phase::Copying, done: index + 1, total: jobs.len() });
            Outcome { job: job.clone(), result }
        })
        .collect()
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
    fn copy_one(&self, job: &CopyJob, opener: &mut Opener) -> Result<Copied, CopyError> {
        let target = self.library.path().join(&job.to);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        opener.read_with(self.takeout.path(), &job.from, |r| write_stream(r, &target))?;
        let copy = self.verified(job, &target)?;
        restore_time(&target, job)?;
        let details_kept =
            if tells(job) { (self.keep)(job, &copy).map_err(CopyError::Details)? } else { false };
        Ok(Copied { details_kept })
    }

    /// What the copy says of itself, once its bytes are found to be the
    /// right ones; another is removed. It is only read for that when the
    /// Takeout says something of it.
    fn verified(&self, job: &CopyJob, target: &Path) -> Result<Facts, CopyError> {
        let item = item_of(job);
        let (keep, sniff) = if tells(job) { looks_into(&item) } else { (false, false) };
        let (actual, kept, moov) = hash_keep_and_sniff(&mut File::open(target)?, keep, sniff)?;
        if self.known.first(actual) != job.content {
            discard(target);
            return Err(CopyError::Mismatch);
        }
        Ok(describe(&item, job.content, kept.as_deref(), moov.as_deref()))
    }
}

/// Whether the file is read whole, and whether its `moov` box is.
fn looks_into(item: &Item) -> (bool, bool) {
    (keeps_in_memory(item), sniffs(item))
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

fn write_stream(reader: &mut dyn Read, target: &Path) -> io::Result<()> {
    let mut out = OpenOptions::new().write(true).create_new(true).open(target)?;
    io::copy(reader, &mut out).and_then(|_| out.sync_all()).inspect_err(|_| discard(target))
}

fn restore_time(target: &Path, job: &CopyJob) -> io::Result<()> {
    job.stamp.map_or(Ok(()), |stamp| crate::clock::set_modified(target, stamp.unix()))
}

fn discard(own_partial_copy: &Path) {
    drop(fs::remove_file(own_partial_copy));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_leaves_no_partial_file() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("partial.jpg");
        fs::write(&target, b"half").expect("write");
        discard(&target);
        assert!(!target.exists());
    }
}
