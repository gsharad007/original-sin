//! Merging the copies a sync service keeps of files two computers changed.
//!
//! A library can be kept in a folder that a sync service keeps the same on
//! several computers. When two of them change one sidecar, or the albums,
//! at once, the service keeps both: one under the usual name and the other
//! under a name of its own. Each such copy is merged into the file it
//! copies and put in the system's bin, so nothing either computer said is
//! lost.
//!
//! Dropbox, Nextcloud and ownCloud name the copy `name (... conflicted copy
//! ...).ext`, and Syncthing `name.sync-conflict-....ext`. Sidecars, the albums,
//! the shared albums, the added folders and the list of what was imported
//! are merged; photos themselves are left for the user to choose between.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sin_catalog::{Albums, Meta, Shares, xmp};
use walkdir::{DirEntry, WalkDir};

use crate::organise::Bin;
use sin_imaging::files::replace;

/// The folder the app keeps the albums in.
const OURS: &str = ".original-sin";

/// What merging found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// The files that copies were merged into.
    pub files: Vec<PathBuf>,
    /// A line for each copy that could not be merged.
    pub failed: Vec<String>,
}

/// Merges every conflict copy in the library, and in the folders added to
/// it, into the file it copies, then puts the copies in the bin.
pub fn merge_conflicts(root: &Path, bin: Bin<'_>) -> Merged {
    let added = crate::folders::load(root).into_iter().filter(|folder| folder.is_dir());
    let mut merged = Merged::default();
    for (copy, original) in
        std::iter::once(root.to_path_buf()).chain(added).flat_map(|f| conflicts(&f))
    {
        match merge_one(&copy, &original, bin) {
            Ok(()) => merged.files.push(original),
            Err(why) => merged.failed.push(format!("{}: {why}", copy.display())),
        }
    }
    merged
}

/// Every conflict copy of a sidecar or of the app's own records below
/// `root`, with the file it copies. Hidden folders other than the app's
/// own are skipped, as the library skips them.
fn conflicts(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let walk =
        WalkDir::new(root).into_iter().filter_entry(|entry| entry.depth() == 0 || shown(entry));
    walk.filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let original = original_name(entry.file_name().to_str()?)?;
            let ours = entry.path().parent().is_some_and(|folder| folder.ends_with(OURS));
            let mergeable = is_sidecar(&original) || (ours && is_record(&original));
            mergeable.then(|| (entry.path().to_path_buf(), entry.path().with_file_name(original)))
        })
        .collect()
}

fn shown(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    !name.starts_with('.') || name == OURS
}

fn is_sidecar(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("xmp"))
}

fn is_record(name: &str) -> bool {
    matches!(name, "albums.json" | "shared.json" | "folders.txt" | "imported.tsv")
}

/// The name of the file a sync service's conflict copy copies, if the
/// name is one.
pub(crate) fn original_name(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    if let Some((original, _)) = stem.split_once(".sync-conflict-") {
        return Some(format!("{original}.{extension}"));
    }
    let (original, inside) = stem.rsplit_once(" (")?;
    let conflicted = inside.strip_suffix(')')?.to_ascii_lowercase().contains("conflicted copy");
    conflicted.then(|| format!("{original}.{extension}"))
}

/// Merges the copy into the original and puts the copy in the bin; with
/// no original left, the copy takes its place.
fn merge_one(copy: &Path, original: &Path, bin: Bin<'_>) -> Result<(), String> {
    if !original.exists() {
        return fs::rename(copy, original).map_err(|e| e.to_string());
    }
    let read = |path: &Path| fs::read_to_string(path).map_err(|e| e.to_string());
    let (ours, theirs) = (read(original)?, read(copy)?);
    let (newer, older) =
        if modified(copy) > modified(original) { (&theirs, &ours) } else { (&ours, &theirs) };
    let name = original.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let text = merged(name, newer, older)?;
    replace(original, text.as_bytes()).map_err(|e| e.to_string())?;
    bin(&[copy.to_path_buf()]).map_err(|e| format!("merged, but could not be put in the bin: {e}"))
}

/// The two texts of one file merged, the newer one's single values kept.
///
/// # Errors
///
/// When either copy cannot be read: taken as empty, what it holds would be
/// lost, so both are left as they are.
fn merged(name: &str, newer: &str, older: &str) -> Result<String, String> {
    let unreadable = || "one of the two cannot be read, so both are left as they are".to_owned();
    Ok(match name {
        "albums.json" => {
            let both = Albums::read(newer).zip(Albums::read(older));
            let (mut albums, older) = both.ok_or_else(unreadable)?;
            albums.merge(older);
            albums.to_json()
        }
        "shared.json" => {
            let both = Shares::read(newer).zip(Shares::read(older));
            let (mut shares, older) = both.ok_or_else(unreadable)?;
            shares.merge(older);
            shares.to_json()
        }
        "folders.txt" | "imported.tsv" => lines_of_both(newer, older),
        _ => merged_sidecars(newer, older).ok_or_else(unreadable)?,
    })
}

/// The two sidecars as one, if both are whole.
fn merged_sidecars(newer: &str, older: &str) -> Option<String> {
    let meta: Meta = xmp::read(newer).merged(&xmp::read(older));
    let are_whole = [newer, older].into_iter().all(crate::sidecar::is_whole);
    are_whole.then(|| xmp::write(Some(newer), &meta))
}

/// Every line of either text once, the newer one's first.
fn lines_of_both(newer: &str, older: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let lines = newer.lines().chain(older.lines()).filter(|line| seen.insert(*line));
    lines.flat_map(|line| [line, "\n"]).collect()
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|metadata| metadata.modified()).ok()
}

#[cfg(test)]
mod tests;
