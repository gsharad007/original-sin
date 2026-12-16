//! Scans of several prints split into a photo for each, straightened and
//! saved beside the scan, then added to the library and chosen.

use std::path::PathBuf;

use sin_catalog::{Entry, Meta};
use sin_core::Facts;
use sin_library::made::Source;

use super::merge::source;
use super::{Cmd, Library, plural};
use crate::app::tasks::Kind;

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// What each scan gave, once all are done or the work was stopped.
    Split(Box<Split>),
}

/// What splitting gave, and the library the scans are in.
#[derive(Clone, Debug)]
pub struct Split {
    pub root: PathBuf,
    pub scans: Vec<Scanned>,
}

/// The scans to split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splitting {
    pub root: PathBuf,
    pub items: Vec<Source>,
}

/// One scan, relative to the library, and the prints saved from it.
#[derive(Clone, Debug)]
pub struct Scanned {
    pub scan: PathBuf,
    pub prints: Result<Vec<Facts>, String>,
}

impl Library {
    pub(super) fn split_prints(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Start => self.start_split(),
            Msg::Split(split) => {
                self.tasks.finish(Kind::Split);
                if self.root.as_ref() == Some(&split.root) {
                    self.add_prints(split.scans);
                } else {
                    self.notice = Some(elsewhere(&split.root));
                }
                Vec::new()
            }
        }
    }

    fn start_split(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        if let Some(why) = self.tasks.why_not(Kind::Split) {
            self.notice = Some(why);
            return Vec::new();
        }
        let items = self.scans();
        if items.is_empty() {
            self.notice =
                Some("Choose the scans to split: photos of prints laid on a scanner.".into());
            return Vec::new();
        }
        let total = items.len();
        self.start(Kind::Split, total, Cmd::Split(Splitting { root, items }))
    }

    /// The photos the work applies to, in the order shown; never videos.
    fn scans(&self) -> Vec<Source> {
        let targets = self.targets();
        let chosen = self.shown.iter().filter(|at| targets.contains(at));
        let photos = chosen.filter_map(|&at| self.catalog.get(at)).filter(|e| !e.is_video());
        photos.map(source).collect()
    }

    /// Adds every print saved to the library, which the scans are in, and
    /// chooses them, and tells what was found.
    fn add_prints(&mut self, scans: Vec<Scanned>) {
        let (mut added, mut split, mut bare, mut failed) = (Vec::new(), 0, Vec::new(), Vec::new());
        for Scanned { scan, prints } in scans {
            match prints {
                Ok(prints) if prints.is_empty() => bare.push(scan.display().to_string()),
                Ok(prints) => {
                    split += 1;
                    added.extend(prints.into_iter().filter_map(|facts| self.add_print(facts)));
                }
                Err(why) => failed.push(why),
            }
        }
        self.recount();
        self.reselect();
        self.selected = added.iter().copied().filter(|at| self.shown.contains(at)).collect();
        self.focus = self.selected.first().copied().or(self.focus);
        self.notice = Some(told(added.len(), split, &bare, &failed));
    }

    fn add_print(&mut self, facts: Facts) -> Option<usize> {
        let meta = facts.said.as_deref().map(Meta::told).unwrap_or_default();
        self.catalog.add(Entry::new(facts, meta))
    }
}

/// Where prints split in another library than the one open now were
/// saved.
fn elsewhere(root: &std::path::Path) -> String {
    format!(
        "The prints were saved beside their scans in {}; open that library to see them.",
        root.display()
    )
}

/// How many prints were saved from how many scans, which scans had none,
/// and what went wrong.
fn told(prints: usize, scans: usize, bare: &[String], failed: &[String]) -> String {
    let mut said = Vec::new();
    if prints > 0 {
        let from = plural(scans, "scan", "scans");
        said.push(format!("Saved {} from {from} beside them.", plural(prints, "print", "prints")));
    }
    if !bare.is_empty() {
        said.push(format!(
            "No prints were found on {}. Prints are found against the scanner's plain lid: \
                leave a gap around each.",
            bare.join(", ")
        ));
    }
    said.extend(failed.iter().cloned());
    if said.is_empty() { "Stopped before any scan was split.".to_owned() } else { said.join(" ") }
}

#[cfg(test)]
mod tests;
