//! Gathers what a Takeout says of its photos in the files beside them: who
//! is on them, which are favourites, and which albums they are in.
//!
//! An album is a folder with a file that gives its title. It holds copies
//! of its photos or, in some exports, only the file about each, the photo
//! itself being in the folder of its year.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_core::{ContentHash, Extras, Gains, only_trashed};

use crate::beside::{self, Beside, Shot, Told};
use crate::export::{export_of, is_albums};
use crate::listing::Listing;
use crate::read::Read;
use crate::source::Opener;

/// The largest file read to see whether it is about an album or a photo:
/// other JSON in a Takeout, such as a location history, can be huge.
const LARGEST: u64 = 1 << 20;

/// What the file beside a photo says of it.
pub(crate) struct Note {
    /// The photo, within the Takeout.
    pub photo: PathBuf,
    /// The folder of both in the whole export.
    pub folder: PathBuf,
    pub content: ContentHash,
    /// The file that says it.
    pub file: PathBuf,
    pub told: Told,
}

/// What the Takeout says of each of its photos.
pub(crate) fn gather(root: &Path, listing: &Listing, read: &Read) -> Gains {
    let loose = loose(root, listing, &read.notes);
    let titles = titles(&loose);
    let own = read.notes.iter().map(|note| (note.photo.as_path(), note.told.extras.clone()));
    let within = listing.media.iter().map(|item| {
        let title = titles.get(item.folder.as_path()).copied();
        (item.relative.as_path(), Extras::new(false, [], title))
    });
    let own = own.chain(within).chain(details(read));
    joined(own.chain(listed(&loose, &titles, &shots(&read.notes))))
}

/// When and where each photo was taken, its caption and whether it is in a
/// bin, as the file beside it says.
fn details(read: &Read) -> impl Iterator<Item = (&Path, Extras)> {
    let noted: BTreeSet<&Path> = read.notes.iter().map(|note| note.photo.as_path()).collect();
    let trashed = only_trashed(&read.facts);
    let told = read.facts.iter();
    let told = told.filter(move |facts| facts.is_trashed() || noted.contains(facts.path()));
    told.map(move |facts| {
        let google = facts.google.as_deref().cloned().unwrap_or_default();
        let is_trashed = trashed.contains(facts.path());
        let (taken, place, caption) = (facts.local, google.place, google.caption);
        let extras = Extras { taken, place, caption, is_trashed, ..Extras::default() };
        (facts.path(), extras)
    })
}

/// The title of each folder that is an album.
fn titles<'a>(loose: &'a [(&Path, Beside)]) -> BTreeMap<&'a Path, &'a str> {
    let titles = loose.iter().filter_map(|(folder, beside)| match beside {
        Beside::Album(title) => Some((*folder, title.as_str())),
        Beside::Photo(_) => None,
    });
    titles.collect()
}

/// What is said of photos that are not beside it, with the album it is
/// said in.
fn listed<'a>(
    loose: &[(&Path, Beside)],
    titles: &BTreeMap<&Path, &str>,
    shots: &Shots<'a>,
) -> Vec<(&'a Path, Extras)> {
    let photos = loose.iter().filter_map(|(folder, beside)| {
        let Beside::Photo(told) = beside else { return None };
        let (photo, _) = (*shots.get(&(export_of(folder), told.shot.as_ref()?))?)?;
        let mut extras = told.extras.clone();
        extras.join(Extras::new(false, [], titles.get(folder).copied()));
        Some((photo, extras))
    });
    photos.collect()
}

/// All that is said of each photo of which anything is.
fn joined<'a>(said: impl Iterator<Item = (&'a Path, Extras)>) -> Gains {
    let mut gains = Gains::new();
    for (photo, extras) in said.filter(|(_, extras)| !extras.is_empty()) {
        gains.entry(photo.to_path_buf()).or_default().join(extras);
    }
    gains
}

/// What each file says that is beside none of the photos, by its folder.
fn loose<'a>(root: &Path, listing: &'a Listing, notes: &[Note]) -> Vec<(&'a Path, Beside)> {
    let taken: BTreeSet<&Path> = notes.iter().map(|note| note.file.as_path()).collect();
    let all = listing.sidecars.iter();
    let files: Vec<(&Path, &Path)> = all.filter(|(_, file)| !taken.contains(file)).collect();
    let read =
        |opener: &mut Opener, (folder, file)| Some((folder, read(opener, root, (folder, file))?));
    files.into_par_iter().map_init(Opener::default, read).flatten().collect()
}

fn read(opener: &mut Opener, root: &Path, (folder, file): (&Path, &Path)) -> Option<Beside> {
    let mut text = Vec::new();
    let read = opener
        .read_with(root, file, |reader| reader.take(LARGEST + 1).read_to_end(&mut text))
        .ok()?;
    let is_small = u64::try_from(read).is_ok_and(|bytes| bytes <= LARGEST);
    is_small.then(|| beside::beside(&String::from_utf8_lossy(&text), is_albums(folder, file)))?
}

/// The photo of each shot of an export, or none where several different ones
/// share its name and moment.
type Shots<'a> = HashMap<(&'a Path, &'a Shot), Option<(&'a Path, ContentHash)>>;

fn shots(notes: &[Note]) -> Shots<'_> {
    let mut shots = HashMap::new();
    for note in notes {
        let photo = (note.photo.as_path(), note.content);
        let Some(shot) = &note.told.shot else { continue };
        let held = shots.entry((export_of(&note.folder), shot)).or_insert(Some(photo));
        *held = held.filter(|(_, content)| *content == note.content);
    }
    shots
}
