//! What people who were shown photos send back: the ones they picked and
//! what they remark, as text that comes through mail and messages whole.
//!
//! ```text
//! Picks from Rome
//! 0001 a1b2c3d4e5 picked
//! 0003 0f1e2d3c4b picked: Please crop the left side
//! 0007 99aabbccdd remark: Not this one?
//! 0009 0a1b2c3d4e-0-8f14e45f picked
//! End of picks
//! ```

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::Catalog;

mod mark;

pub use mark::Mark;

const TITLE: &str = "Picks from ";
const END: &str = "End of picks";

/// What was said of one photo.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pick {
    mark: Mark,
    picked: bool,
    remark: String,
}

impl Pick {
    fn parse(line: &str) -> Option<Self> {
        let (at, mark) = line.split_whitespace().enumerate().find_map(marked)?;
        let said = line.split_whitespace().skip(at + 1).collect::<Vec<_>>().join(" ");
        let (word, remark) = said.split_once(':').unwrap_or((&said, ""));
        let picked = word == "picked";
        (picked || word == "remark").then(|| Self { mark, picked, remark: remark.trim().into() })
    }
}

impl Pick {
    /// Adds the rest of a remark that was broken into lines.
    fn go_on(&mut self, line: &str) {
        if !self.remark.is_empty() && !line.is_empty() {
            self.remark.extend([" ", line]);
        }
    }
}

fn marked((at, word): (usize, &str)) -> Option<(usize, Mark)> {
    Some((at, Mark::parse(word)?))
}

/// The picks some text holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks {
    /// What the photos were shown as.
    pub title: Option<String>,
    said: Vec<Pick>,
    /// Whether the next line may go on with the last remark.
    open: bool,
}

/// The photos of a catalog that picks are of, by where they are in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    /// Those picked, in the catalog's order.
    pub photos: Vec<usize>,
    /// What is remarked of photos, picked or not.
    pub remarks: Vec<(usize, String)>,
    /// How many are of photos that the catalog does not have.
    pub lost: usize,
}

/// Reads the picks out of a text, which may have more around them, be
/// quoted as in an answer to a mail, or hold those of several people.
#[must_use]
pub fn read(text: &str) -> Picks {
    let mut picks = Picks::default();
    for line in text.lines().map(|line| line.trim_matches(['>', ' ', '\t', '\r'])) {
        match Pick::parse(line) {
            Some(pick) => picks.add(pick),
            None => picks.pass(line),
        }
    }
    picks
}

impl Picks {
    fn add(&mut self, pick: Pick) {
        self.said.push(pick);
        self.open = true;
    }

    /// A line that is no pick: the title, the end, or the rest of the
    /// remark before it, which mail breaks into lines.
    fn pass(&mut self, line: &str) {
        let title = line.strip_prefix(TITLE).map(|title| title.trim().to_owned());
        self.open &= title.is_none() && !line.starts_with(END);
        self.title = self.title.take().or(title);
        if self.open
            && let Some(last) = self.said.last_mut()
        {
            last.go_on(line);
        }
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.said.is_empty()
    }

    /// The photos they are of.
    #[must_use]
    pub fn among(&self, catalog: &Catalog) -> Picked {
        let mut said = self.by_photo(&catalog.places_of(self.said.iter().map(|pick| pick.mark)));
        let lost = said.remove(&None).into_iter().flatten().map(|pick| pick.mark);
        let lost = lost.collect::<BTreeSet<_>>().len();
        let mut found = Picked { lost, ..Picked::default() };
        for (at, picks) in said.iter().filter_map(|(at, picks)| at.map(|at| (at, picks))) {
            found.take(at, picks);
        }
        found
    }

    /// The picks of the photo at each place, and those of none.
    fn by_photo(&self, places: &BTreeMap<Mark, usize>) -> BTreeMap<Option<usize>, Vec<&Pick>> {
        let mut said: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for pick in &self.said {
            said.entry(pick.mark.found(places)).or_default().push(pick);
        }
        said
    }
}

impl Picked {
    /// Takes in what everyone said of one photo.
    fn take(&mut self, at: usize, picks: &[&Pick]) {
        self.photos.extend(picks.iter().any(|pick| pick.picked).then_some(at));
        let remarks = picks.iter().map(|pick| pick.remark.as_str());
        let remarks: Vec<&str> = remarks.filter(|remark| !remark.is_empty()).collect();
        self.remarks.extend((!remarks.is_empty()).then(|| (at, remarks.join(" \u{b7} "))));
    }
}

#[cfg(test)]
mod tests;
