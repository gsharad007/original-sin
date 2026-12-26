//! Files while they are being made, and how they get their names.
//!
//! Each is written under a name of its own that says nothing of the file,
//! after that name was put on record in the app's own folder. So what a
//! crash left can be cleared later by its record alone, and never a file
//! of someone else's whose name only looks like one.

use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const ENDING: &str = "original-sin-partial";
/// How old a record must be to be of work that a crash ended.
const LEFT_BEHIND: Duration = Duration::from_hours(24);

/// The files being made by one piece of work, one at a time, on record.
#[derive(Debug)]
pub struct Unfinished {
    root: PathBuf,
    record: PathBuf,
    token: String,
    made: AtomicU64,
}

impl Unfinished {
    /// For work on files under `root`, recorded in the app's own folder
    /// `own`. What such work left there long ago is cleared first.
    #[must_use]
    pub fn begun(root: &Path, own: &Path) -> Self {
        clear_left_behind(root, own);
        let token = token();
        let record = own.join(named(&token, 0));
        Self { root: root.to_path_buf(), record, token, made: AtomicU64::new(0) }
    }

    /// The name to make a file under that is to be `target`, once it is on
    /// record.
    ///
    /// # Errors
    ///
    /// Fails when the record cannot be written.
    pub fn name_for(&self, target: &Path) -> io::Result<PathBuf> {
        let count = self.made.fetch_add(1, Ordering::Relaxed) + 1;
        let partial = target.with_file_name(named(&self.token, count));
        if let Some(own) = self.record.parent() {
            fs::create_dir_all(own)?;
        }
        let said = partial.strip_prefix(&self.root).unwrap_or(&partial);
        fs::write(&self.record, said.to_string_lossy().as_bytes())?;
        Ok(partial)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // WHY: a record that stays names a file that is gone, and is cleared another time
        let _cleared = fs::remove_file(&self.record);
    }
}

/// Whether a file's name is one of a file still being made, or of a record
/// of one.
#[must_use]
pub fn is_unfinished(path: &Path) -> bool {
    parts_of(path).is_some()
}

/// The token and count in the name of a file being made.
fn parts_of(path: &Path) -> Option<(&str, u64)> {
    let name = path.file_name()?.to_str()?.strip_prefix('.')?;
    let (token, count) = name.strip_suffix(ENDING)?.strip_suffix('.')?.split_once('-')?;
    let is_token = token.len() == 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit());
    count.parse().ok().filter(|_| is_token).map(|count| (token, count))
}

fn named(token: &str, count: u64) -> String {
    format!(".{token}-{count}.{ENDING}")
}

/// What no other work has: by chance, and by when and in which process it
/// began.
fn token() -> String {
    let chance = RandomState::new().build_hasher().finish();
    let of = format!("{chance} {:?} {}", crate::clock::now(), std::process::id());
    blake3::hash(of.as_bytes()).to_hex().chars().take(32).collect()
}

/// Clears what the old records in `own` name, and the records.
fn clear_left_behind(root: &Path, own: &Path) {
    let entries = fs::read_dir(own).into_iter().flatten().filter_map(Result::ok);
    for record in entries.map(|entry| entry.path()).filter(|path| is_left_behind(path)) {
        let left = fs::read_to_string(&record).map(|said| root.join(said));
        let left = left.ok().filter(|left| is_named_by(&record, left));
        // WHY: one that cannot be cleared now is hidden, and does no harm
        let _cleared = left.map(fs::remove_file);
        drop(fs::remove_file(&record));
    }
}

fn is_named_by(record: &Path, left: &Path) -> bool {
    let token = |path| parts_of(path).map(|(token, _)| token);
    token(left).is_some() && token(left) == token(record)
}

fn is_left_behind(path: &Path) -> bool {
    let written = || fs::symlink_metadata(path).and_then(|found| found.modified()).ok();
    parts_of(path).is_some_and(|(_, count)| count == 0)
        && written().and_then(|at| at.elapsed().ok()).is_some_and(|age| age >= LEFT_BEHIND)
}

/// Gives the finished file its name, never in the place of another file: by
/// a second name for the same bytes, or where the disk has no such thing by
/// moving it. Only then is the first name gone.
///
/// # Errors
///
/// Fails when a file has the name, or it cannot be given.
pub fn publish(partial: &Path, target: &Path) -> io::Result<()> {
    match fs::hard_link(partial, target) {
        Ok(()) => fs::remove_file(partial).inspect_err(|_| drop(fs::remove_file(target))),
        Err(_) => moved(partial, target),
    }
}

/// Takes the name with an empty file first, which fails when any is there,
/// then puts the finished one in the place of that.
fn moved(partial: &Path, target: &Path) -> io::Result<()> {
    drop(File::create_new(target)?);
    fs::rename(partial, target).inspect_err(|_| drop(fs::remove_file(target)))
}

#[cfg(test)]
mod tests;
