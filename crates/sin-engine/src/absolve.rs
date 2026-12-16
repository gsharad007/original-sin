use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use sin_core::{ContentHash, CopyJob, Library, Root, Roots, Takeout};

use crate::cancel::Cancel;
use crate::ledger;
use crate::probe::hash_and_keep;
use crate::progress::{Phase, Progress, Report};
use crate::restore;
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
/// the scan saw and stamps it from its sidecar, reporting progress and
/// stopping when asked.
pub fn absolve(
    roots: &Roots,
    jobs: &[CopyJob],
    cancel: &Cancel,
    report: Report<'_>,
) -> Vec<Outcome> {
    let mut opener = Opener::default();
    jobs.iter()
        .enumerate()
        .take_while(|_| !cancel.is_requested())
        .map(|(index, job)| {
            let result = copy_one(roots.library(), roots.takeout(), job, &mut opener);
            report(Progress { phase: Phase::Copying, done: index + 1, total: jobs.len() });
            Outcome { job: job.clone(), result }
        })
        .collect()
}

fn copy_one(
    library: &Root<Library>,
    takeout: &Root<Takeout>,
    job: &CopyJob,
    opener: &mut Opener,
) -> Result<Copied, CopyError> {
    let target = library.path().join(&job.to);
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let metadata_restored = land(library.path(), takeout, job, opener)?;
    restore_time(&target, job)?;
    Ok(Copied { metadata_restored })
}

fn land(
    library: &Path,
    takeout: &Root<Takeout>,
    job: &CopyJob,
    opener: &mut Opener,
) -> Result<bool, CopyError> {
    let target = library.join(&job.to);
    let Some(patched) = restored_bytes(takeout, job, opener)? else {
        opener.read_with(takeout.path(), &job.from, |reader| write_stream(reader, &target))?;
        verify(&target, &job.content)?;
        return Ok(false);
    };
    let result = hash_of(&patched);
    write_bytes(&target, &patched)?;
    verify(&target, &result)?;
    ledger::record(library, &result, &job.content).map_err(CopyError::Ledger)?;
    Ok(true)
}

fn restored_bytes(
    takeout: &Root<Takeout>,
    job: &CopyJob,
    opener: &mut Opener,
) -> Result<Option<Vec<u8>>, CopyError> {
    if !patchable(&job.to, job.bytes) {
        return Ok(None);
    }
    let bytes = opener.read_all(takeout.path(), &job.from)?;
    if hash_of(&bytes) != job.content {
        return Err(CopyError::Mismatch);
    }
    Ok(restore::patched(&bytes, job))
}

fn patchable(to: &Path, bytes: u64) -> bool {
    let is_jpeg = to
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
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

fn verify(target: &Path, expected: &ContentHash) -> Result<(), CopyError> {
    let (actual, _) = hash_and_keep(&mut File::open(target)?, false)?;
    if actual == *expected {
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
        assert!(matches!(verify(&target, &hash_of(b"expected")), Err(CopyError::Mismatch)));
        assert!(!target.exists());
    }

    #[test]
    fn a_right_copy_is_kept() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("copy.jpg");
        fs::write(&target, b"same").expect("write");
        assert!(verify(&target, &hash_of(b"same")).is_ok());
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
