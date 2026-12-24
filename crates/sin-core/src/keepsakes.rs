//! What a Takeout says of its photos besides the photos themselves: their
//! albums, the people named on them and the favourites, and which photos of
//! the library each belongs to.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::plan::{Action, SkipReason};
use crate::verdict::{Doubt, Judgement, Verdict};

/// What is said of one photo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// Whether it is a favourite.
    pub favorite: bool,
    /// The names of the people on it.
    pub people: BTreeSet<String>,
    /// The names of the albums it is in.
    pub albums: BTreeSet<String>,
}

impl Extras {
    /// Says this of a photo.
    #[must_use]
    pub fn new<'a>(
        favorite: bool,
        people: impl IntoIterator<Item = &'a str>,
        albums: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        let owned = |name: &str| name.to_owned();
        Self {
            favorite,
            people: people.into_iter().map(owned).collect(),
            albums: albums.into_iter().map(owned).collect(),
        }
    }

    /// Whether nothing is said.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Takes in what else is said of the photo.
    pub fn join(&mut self, other: &Self) {
        self.favorite |= other.favorite;
        self.people.extend(other.people.iter().cloned());
        self.albums.extend(other.albums.iter().cloned());
    }

    /// What this says that `known` does not; people are the same in any case.
    #[must_use]
    pub fn beyond(mut self, known: &Self) -> Self {
        let named = |name: &String| known.people.iter().any(|k| k.eq_ignore_ascii_case(name));
        self.favorite &= !known.favorite;
        self.people.retain(|name| !named(name));
        self.albums.retain(|name| !known.albums.contains(name));
        self
    }
}

/// What is said of photos, by the path of each.
pub type Gains = BTreeMap<PathBuf, Extras>;

/// What the Takeout says of its photos, and the library of those they match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keepsakes {
    /// What the Takeout says, by the path of each of its files.
    pub brought: Gains,
    /// What the library already says, by the path of each of its photos.
    pub known: Gains,
}

impl Keepsakes {
    /// What carrying out these actions would add to the library's photos, new
    /// ones and old, by where each is or will be. The judgements are in the
    /// same order.
    #[must_use]
    pub fn gains(&self, judgements: &[Judgement], actions: &[Action]) -> Gains {
        let mut gains = Gains::new();
        let told = homes(judgements, actions)
            .into_iter()
            .filter_map(|(path, home)| Some((self.brought.get(path)?, home)));
        for (extras, home) in told {
            gains.entry(home.to_path_buf()).or_default().join(extras);
        }
        gains.into_iter().filter_map(|gain| self.news(gain)).collect()
    }

    /// What is said of a library photo that it does not know, if anything.
    fn news(&self, (home, extras): (PathBuf, Extras)) -> Option<(PathBuf, Extras)> {
        let new = match self.known.get(&home) {
            Some(known) => extras.beyond(known),
            None => extras,
        };
        (!new.is_empty()).then_some((home, new))
    }
}

/// The library photo each Takeout file is, or becomes.
fn homes<'a>(judgements: &'a [Judgement], actions: &'a [Action]) -> Vec<(&'a Path, &'a Path)> {
    let both = || judgements.iter().zip(actions);
    let own: BTreeMap<&Path, &Path> =
        both().filter_map(|(j, a)| Some((j.takeout.as_path(), home(j, a)?))).collect();
    let via = |(judgement, action): (&'a Judgement, &'a Action)| {
        let path = judgement.takeout.as_path();
        Some((path, *own.get(stand_in(action).unwrap_or(path))?))
    };
    both().filter_map(via).collect()
}

/// The Takeout file with the same bytes that was judged for this one.
fn stand_in(action: &Action) -> Option<&Path> {
    match action {
        Action::Skip { why: SkipReason::Redundant { of }, .. } => Some(of),
        _ => None,
    }
}

/// Where in the library the file itself is or goes, if that is sure and the
/// library shows it.
fn home<'a>(judgement: &'a Judgement, action: &'a Action) -> Option<&'a Path> {
    let home = match action {
        Action::Copy(job) => Some(job.to.as_path()),
        Action::Skip { why: SkipReason::Covered { by, .. }, .. } => Some(by.as_path()),
        Action::Skip { why: SkipReason::KeptOriginal, .. } => original(judgement),
        _ => None,
    };
    home.filter(|home| is_browsed(home))
}

/// The photo the user kept rather than the Takeout's, if there is only one
/// it could be and the two show the same.
fn original(judgement: &Judgement) -> Option<&Path> {
    match &judgement.verdict {
        Verdict::Review { doubt: Doubt::Richer | Doubt::Lookalike, candidates } => {
            candidates.first().filter(|_| candidates.len() == 1).map(PathBuf::as_path)
        }
        _ => None,
    }
}

/// Whether the library shows the photo: those in zips and hidden folders
/// only save copying them again.
fn is_browsed(home: &Path) -> bool {
    let is_shown = |folder: &OsStr| {
        let name = folder.to_string_lossy().to_lowercase();
        let is_zip = Path::new(&name).extension() == Some(OsStr::new("zip"));
        !name.starts_with('.') && name != "@eadir" && !is_zip
    };
    home.parent().is_none_or(|parent| parent.iter().all(is_shown))
}

#[cfg(test)]
mod tests;
