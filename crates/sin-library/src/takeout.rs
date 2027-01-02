//! Keeps what a Google Takeout says of its photos in the library.
//!
//! That is the dates, places and captions the photos themselves do not
//! give, and the albums, people and favourites. It only ever adds to what
//! the library says already, and nothing is written into a photo.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Albums, Flag, When};
use sin_core::{CopyJob, Extras, Facts, Gains, Judgement, LocalSecond, Verdict};
use sin_engine::Scan;

use crate::away::side_by_side;
use crate::sidecar::{load_albums, read_meta_or, read_meta_or_own, save_albums, write_meta};

/// Says in the sidecar of a file just copied from a Takeout what the
/// Takeout says of it and the file itself does not.
///
/// That is when and where it was taken, and its caption. Gives whether
/// there was anything to say.
///
/// # Errors
///
/// Fails when the sidecar cannot be read or written.
pub fn keep_details(root: &Path, job: &CopyJob, copy: &Facts) -> io::Result<bool> {
    let before = read_meta_or(root, &job.to, copy.said.as_deref());
    let mut meta = before.clone();
    if copy.local.is_none() && copy.utc.is_none() && meta.taken.is_none() {
        let clock = job.clock.or_else(|| job.taken.and_then(sin_engine::clock_here));
        meta.taken = clock.filter(|_| job.taken.is_some()).map(When::At);
    }
    if copy.place.is_none() && meta.place.is_none() {
        meta.place = job.place;
    }
    if meta.caption.is_none() {
        meta.caption.clone_from(&job.caption);
    }
    if meta == before {
        return Ok(false);
    }
    write_meta(root, &job.to, &meta).map(|()| true)
}

/// What the library in `root` says already of the photos the Takeout may be
/// telling of; nothing if it tells of none.
#[must_use]
pub fn known(root: &Path, scan: &Scan) -> Gains {
    if scan.keepsakes.brought.is_empty() {
        return Gains::new();
    }
    let met: BTreeSet<&Path> = scan.judgements.iter().flat_map(met).collect();
    let albums = load_albums(root);
    let photos = scan.library.par_iter().filter(|facts| met.contains(facts.path()));
    photos.map(|facts| (facts.path.clone(), said_of(root, facts, &albums))).collect()
}

/// Stands for a date someone gave, however exact: it is never replaced.
const TOLD: Option<LocalSecond> = Some(LocalSecond::from_unix(0));

/// The library photos a Takeout file is or may be.
fn met(judgement: &Judgement) -> impl Iterator<Item = &Path> {
    let photos = match &judgement.verdict {
        Verdict::Covered { by, .. } => std::slice::from_ref(by),
        Verdict::Review { candidates, .. } => candidates.as_slice(),
        _ => &[],
    };
    photos.iter().map(PathBuf::as_path)
}

fn said_of(root: &Path, facts: &Facts, albums: &Albums) -> Extras {
    let meta = read_meta_or(root, facts.path(), facts.said.as_deref());
    Extras {
        taken: meta.taken.and(TOLD).or(facts.local),
        place: meta.place.or(facts.place),
        caption: meta.caption.clone(),
        // WHY: a photo picked or rejected is decided on already
        is_trashed: meta.flag != Flag::Unflagged,
        ..Extras::new(meta.favorite, meta.names(), albums.albums_of(facts.path()))
    }
}

/// Adds these albums, people, favourites and details to the photos of the library in
/// `root`: albums to its record of them, the rest to each photo's sidecar.
///
/// # Errors
///
/// Says what could not be kept; the rest is.
pub fn keep(root: &Path, gains: &Gains) -> Result<(), String> {
    let details = gains.iter().filter(|(_, extras)| has_words(extras));
    let details = details.map(|gain| (gain.0.as_path(), gain));
    let failed = side_by_side(details, |gain| tell(root, gain).err());
    let albums = add_to_albums(root, gains).map_err(|why| format!("albums: {why}"));
    let failed: Vec<String> = albums.err().into_iter().chain(photos(&failed)).collect();
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// Whether anything is said for the photo's own sidecar.
fn has_words(extras: &Extras) -> bool {
    extras.favorite || extras.is_trashed || !extras.people.is_empty() || extras.has_details()
}

/// Which photos could not be told of, if any.
fn photos(failed: &[String]) -> Option<String> {
    match failed {
        [] => None,
        [one] => Some(one.clone()),
        [first, ..] => Some(format!("{} photos, such as {first}", failed.len())),
    }
}

/// Says this of the photo too, beside what its sidecar or the photo itself
/// says.
fn tell(root: &Path, (photo, extras): (&PathBuf, &Extras)) -> Result<(), String> {
    let mut meta = read_meta_or_own(root, photo);
    meta.gain(extras);
    write_meta(root, photo, &meta).map_err(|why| format!("{}: {why}", photo.display()))
}

fn add_to_albums(root: &Path, gains: &Gains) -> io::Result<()> {
    let mut albums = load_albums(root);
    let before = albums.clone();
    albums.gain(gains);
    if albums == before { Ok(()) } else { save_albums(root, &albums) }
}

#[cfg(test)]
mod tests;
