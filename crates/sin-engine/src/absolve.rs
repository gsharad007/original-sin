use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use sin_core::{ContentHash, CopyJob, Library, Root, Roots, Takeout};

use crate::cancel::Cancel;
use crate::ledger;
use crate::probe::hash_and_keep;
use crate::progress::{Phase, Progress, Report};
use crate::restore;
use crate::rewritten::Rewritten;
use crate::source::Opener;

const MAX_PATCHED_BYTES: u64 = 67_108_864;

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
    /// The file was copied, but the import ledger could not record it.
    #[error("copied, but the import ledger could not be updated: {0}")]
    Ledger(io::Error),
}

/// A file copied into the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copied {
    /// Whether the time, place and caption from its sidecar were written into
    /// it.
    pub metadata_restored: bool,
}

/// What became of one copy.
#[derive(Debug)]
pub struct Outcome {
    /// The copy asked for.
    pub job: CopyJob,
    /// The copy made, or why it failed.
    pub result: Result<Copied, CopyError>,
}

/// Copies each file from the Takeout into the library, checks it against what
/// the scan saw and stamps it from its sidecar.
///
/// It reports progress and stops when asked. A photo this app wrote into, as `known` tells, is
/// known by its first hash and holds other bytes.
pub fn absolve(
    roots: &Roots,
    (jobs, known): (&[CopyJob], &Rewritten),
    cancel: &Cancel,
    report: Report<'_>,
) -> Vec<Outcome> {
    let mut opener = Opener::default();
    let copying = Copying { library: roots.library(), takeout: roots.takeout(), known };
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

/// Where files are copied to and from, and which this app wrote into.
struct Copying<'a> {
    library: &'a Root<Library>,
    takeout: &'a Root<Takeout>,
    known: &'a Rewritten,
}

impl Copying<'_> {
    fn copy_one(&self, job: &CopyJob, opener: &mut Opener) -> Result<Copied, CopyError> {
        let target = self.library.path().join(&job.to);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        let metadata_restored = self.land(job, opener)?;
        restore_time(&target, job)?;
        Ok(Copied { metadata_restored })
    }

    fn land(&self, job: &CopyJob, opener: &mut Opener) -> Result<bool, CopyError> {
        let target = self.library.path().join(&job.to);
        let Some(patched) = self.restored_bytes(job, opener)? else {
            opener.read_with(self.takeout.path(), &job.from, |r| write_stream(r, &target))?;
            verify(&target, |hash| self.known.first(hash) == job.content)?;
            return Ok(false);
        };
        let result = hash_of(&patched);
        write_bytes(&target, &patched)?;
        verify(&target, |hash| hash == result)?;
        ledger::record(self.library.path(), &result, &job.content).map_err(CopyError::Ledger)?;
        Ok(true)
    }

    fn restored_bytes(
        &self,
        job: &CopyJob,
        opener: &mut Opener,
    ) -> Result<Option<Vec<u8>>, CopyError> {
        if !patchable(&job.to, job.bytes) {
            return Ok(None);
        }
        let bytes = opener.read_all(self.takeout.path(), &job.from)?;
        if self.known.first(hash_of(&bytes)) != job.content {
            return Err(CopyError::Mismatch);
        }
        Ok(restore::patched(&bytes, job))
    }
}

fn patchable(to: &Path, bytes: u64) -> bool {
    let is = |e: &std::ffi::OsStr| ["jpg", "jpeg"].iter().any(|jpeg| e.eq_ignore_ascii_case(jpeg));
    let is_jpeg = to.extension().is_some_and(is);
    is_jpeg && bytes <= MAX_PATCHED_BYTES
}

fn hash_of(bytes: &[u8]) -> ContentHash {
    ContentHash::from_bytes(*blake3::hash(bytes).as_bytes())
}

fn write_stream(reader: &mut dyn Read, target: &Path) -> io::Result<()> {
    let mut out = OpenOptions::new().write(true).create_new(true).open(target)?;
    io::copy(reader, &mut out).and_then(|_| out.sync_all()).inspect_err(|_| discard(target))
}

fn write_bytes(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut out = OpenOptions::new().write(true).create_new(true).open(target)?;
    out.write_all(bytes).and_then(|()| out.sync_all()).inspect_err(|_| discard(target))
}

fn verify(target: &Path, is_right: impl Fn(ContentHash) -> bool) -> Result<(), CopyError> {
    let (actual, _) = hash_and_keep(&mut File::open(target)?, false)?;
    if is_right(actual) {
        return Ok(());
    }
    discard(target);
    Err(CopyError::Mismatch)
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
    fn only_jpegs_up_to_the_limit_are_patched() {
        assert!(patchable(Path::new("a.jpg"), 0));
        assert!(patchable(Path::new("a.JPEG"), MAX_PATCHED_BYTES));
        assert!(!patchable(Path::new("a.jpg"), MAX_PATCHED_BYTES + 1));
        assert!(!patchable(Path::new("a.png"), 10));
        assert!(!patchable(Path::new("jpg"), 10));
    }

    #[test]
    fn a_wrong_copy_is_rejected_and_removed() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("copy.jpg");
        fs::write(&target, b"actual").expect("write");
        assert!(matches!(
            verify(&target, |hash| hash == hash_of(b"expected")),
            Err(CopyError::Mismatch)
        ));
        assert!(!target.exists());
    }

    #[test]
    fn a_right_copy_is_kept() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("copy.jpg");
        fs::write(&target, b"same").expect("write");
        assert!(verify(&target, |hash| hash == hash_of(b"same")).is_ok());
        assert!(target.exists());
    }

    #[test]
    fn a_failed_write_leaves_no_partial_file() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("partial.jpg");
        fs::write(&target, b"half").expect("write");
        discard(&target);
        assert!(!target.exists());
    }
}
