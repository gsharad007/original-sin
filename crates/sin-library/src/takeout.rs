//! Keeps the albums, people and favourites of a Google Takeout in the
//! library, only ever adding to what it says already.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::Albums;
use sin_core::{Extras, Facts, Gains, Judgement, Verdict};
use sin_engine::Scan;

use crate::sidecar::{load_albums, read_meta_or, said_by, save_albums, write_meta};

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
    Extras::new(meta.favorite, meta.names(), albums.albums_of(facts.path()))
}

/// Adds these albums, people and favourites to the photos of the library in
/// `root`: albums to its record of them, the rest to each photo's sidecar.
///
/// # Errors
///
/// Says what could not be kept; the rest is.
pub fn keep(root: &Path, gains: &Gains) -> Result<(), String> {
    let details = gains.iter().filter(|(_, extras)| extras.favorite || !extras.people.is_empty());
    let failed: Vec<String> = details.filter_map(|gain| tell(root, gain).err()).collect();
    let albums = add_to_albums(root, gains).map_err(|why| format!("albums: {why}"));
    let failed: Vec<String> = albums.err().into_iter().chain(photos(&failed)).collect();
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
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
    let said = said_by(&root.join(photo));
    let mut meta = read_meta_or(root, photo, said.as_ref());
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
