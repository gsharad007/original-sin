//! What a Takeout says of its photos besides the photos themselves: their
//! albums, the people named on them, the favourites, and when and where
//! each was taken, and which photos of the library each belongs to.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::facts::before_trash;
use crate::plan::{Action, CopyJob, SkipReason};
use crate::verdict::{Doubt, Judgement, Verdict};

mod extras;

pub use extras::Extras;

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
        let brought = by_name(&self.brought);
        let known = Known { library: by_name(&self.known), copies: copies(actions) };
        let told = homes(judgements, actions)
            .into_iter()
            .filter_map(|(path, home)| Some((home, *brought.get(path.as_os_str())?)));
        joined(told.map(|(home, extras)| (home, known.news(home, extras))))
    }
}

/// All that is said of each photo together, where anything is.
fn joined<'a>(news: impl Iterator<Item = (&'a Path, Extras)>) -> Gains {
    let mut gains = HashMap::<&OsStr, Extras>::new();
    for (home, extras) in news {
        gains.entry(home.as_os_str()).or_default().join(extras);
    }
    let gains = gains.into_iter().filter(|(_, extras)| !extras.is_empty());
    gains.map(|(home, extras)| (home.into(), extras)).collect()
}

/// What is known already of the photos of the library and of the copies to
/// make.
struct Known<'a> {
    library: HashMap<&'a OsStr, &'a Extras>,
    copies: HashMap<&'a OsStr, Extras>,
}

impl Known<'_> {
    /// What is said of the photo at `home` and not known of it.
    fn news(&self, home: &Path, said: &Extras) -> Extras {
        let home = home.as_os_str();
        let known = self.library.get(home).copied().or_else(|| self.copies.get(home));
        known.map_or_else(|| said.clone(), |known| said.beyond(known))
    }
}

/// The same by the text of each path: finding a path among a hundred
/// thousand in order compares it part by part.
fn by_name(gains: &Gains) -> HashMap<&OsStr, &Extras> {
    gains.iter().map(|(path, extras)| (path.as_os_str(), extras)).collect()
}

/// What each copy to make already brings along, by where it goes. One in a
/// bin is copied because someone wants it back, so that is not said of it.
fn copies(actions: &[Action]) -> HashMap<&OsStr, Extras> {
    let jobs = actions.iter().filter_map(|action| match action {
        Action::Copy(job) => Some((job.to.as_os_str(), carried(job))),
        _ => None,
    });
    jobs.collect()
}

fn carried(job: &CopyJob) -> Extras {
    let CopyJob { clock, place, caption, .. } = job;
    Extras {
        taken: *clock,
        place: *place,
        caption: caption.clone(),
        is_trashed: true,
        ..Extras::default()
    }
}

/// The library photo each Takeout file is, or becomes.
fn homes<'a>(judgements: &'a [Judgement], actions: &'a [Action]) -> Vec<(&'a Path, &'a Path)> {
    let both = || judgements.iter().zip(actions);
    let own: HashMap<&OsStr, &Path> =
        both().filter_map(|(j, a)| Some((j.takeout.as_os_str(), home(j, a)?))).collect();
    let via = |(judgement, action): (&'a Judgement, &'a Action)| {
        let path = judgement.takeout.as_path();
        Some((path, *own.get(stand_in(judgement, action).unwrap_or(path).as_os_str())?))
    };
    both().filter_map(via).collect()
}

/// The Takeout file judged or taken in the place of this one.
fn stand_in<'a>(judgement: &'a Judgement, action: &'a Action) -> Option<&'a Path> {
    match (action, &judgement.verdict) {
        (Action::Skip { why: SkipReason::Redundant { of }, .. }, _) => Some(of),
        (
            Action::Skip { why: SkipReason::KeptOriginal, .. },
            Verdict::Review { doubt: Doubt::Poorer, candidates },
        ) => candidates.first().map(PathBuf::as_path),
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

/// The photo the user kept rather than the Takeout's, if the two were taken
/// at one moment and show the same. One that only looks like it may be
/// another photo.
fn original(judgement: &Judgement) -> Option<&Path> {
    match &judgement.verdict {
        Verdict::Review { doubt: Doubt::Richer | Doubt::Same, candidates } => {
            candidates.first().filter(|_| candidates.len() == 1).map(PathBuf::as_path)
        }
        _ => None,
    }
}

/// Whether the library shows the photo among the rest: those in zips and
/// hidden folders only save copying them again, and one in a phone's bin is
/// not in use.
fn is_browsed(home: &Path) -> bool {
    let is_shown = |folder: &OsStr| {
        let name = folder.to_string_lossy().to_lowercase();
        let is_zip = Path::new(&name).extension() == Some(OsStr::new("zip"));
        !name.starts_with('.') && name != "@eadir" && !is_zip
    };
    let is_trashed = home.file_name().and_then(OsStr::to_str).and_then(before_trash).is_some();
    !is_trashed && home.parent().is_none_or(|parent| parent.iter().all(is_shown))
}

#[cfg(test)]
mod tests;
