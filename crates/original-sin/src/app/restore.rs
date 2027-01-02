//! Bringing a library, or what is missing from it, back from its backup.
//!
//! One dialog asks for the backup and the folder it goes back to, and
//! compares the two as soon as it has both. Nothing is copied until it
//! has said what would be, and that is agreed to. Then the copying goes on
//! in the background, and the library is opened, or read again.

use std::path::PathBuf;

use sin_backup::{Found, Lot, Order, Summary};

mod comparing;
mod steps;

/// The two folders of a restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Backup,
    Library,
}

/// The files that can be asked for together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Missing,
    Damaged,
    Changed,
}

impl Part {
    pub const ALL: [Self; 3] = [Self::Missing, Self::Damaged, Self::Changed];
}

/// Which parts are asked for: at first only what is missing, which takes
/// the place of nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    missing: bool,
    damaged: bool,
    changed: bool,
}

impl Default for Wanted {
    fn default() -> Self {
        Self { missing: true, damaged: false, changed: false }
    }
}

impl Wanted {
    #[must_use]
    pub const fn has(self, part: Part) -> bool {
        match part {
            Part::Missing => self.missing,
            Part::Damaged => self.damaged,
            Part::Changed => self.changed,
        }
    }

    const fn set(&mut self, part: Part, on: bool) {
        match part {
            Part::Missing => self.missing = on,
            Part::Damaged => self.damaged = on,
            Part::Changed => self.changed = on,
        }
    }
}

/// The dialog, while it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restore {
    pub backup: Option<PathBuf>,
    pub library: Option<PathBuf>,
    /// How the two compare, or why they cannot be compared.
    pub found: Option<Result<Found, String>>,
    pub wanted: Wanted,
    /// Whether every file was read, to find those that went bad.
    pub deep: bool,
    /// The comparison was stopped before it told anything.
    pub stopped: bool,
    /// Compare them once what goes on has stopped, as they were changed.
    again: bool,
}

/// Where from and where to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub backup: PathBuf,
    pub library: PathBuf,
}

/// A comparison of the two; deep, by reading every file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub route: Route,
    pub deep: bool,
}

/// How bringing files back went.
#[derive(Debug)]
pub struct Report {
    pub route: Route,
    pub result: Result<Summary, String>,
}

impl Report {
    /// How many files were brought back.
    fn brought(&self) -> usize {
        self.result.as_ref().map_or(0, |summary| summary.added + summary.replaced)
    }
}

#[derive(Debug)]
pub enum Msg {
    Open,
    Close,
    Browse(End),
    Picked(End, PathBuf),
    /// Read every file of both, to find those that went bad.
    Deep,
    /// Compare the two again, once that was stopped.
    Again,
    /// How the two compare; nothing if that was stopped.
    Compared(Look, Result<Option<Found>, String>),
    Want(Part, bool),
    Start,
    Done(Box<Report>),
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Cmd {
    PickFolder(End),
    Compare(Look),
    BringBack { route: Route, order: Order },
    Stop,
}

impl Restore {
    /// The files of one part, once compared.
    #[must_use]
    pub fn lot(&self, part: Part) -> Option<&Lot> {
        let found = self.found.as_ref()?.as_ref().ok()?;
        Some(match part {
            Part::Missing => &found.missing,
            Part::Damaged => &found.damaged,
            Part::Changed => &found.changed,
        })
    }

    /// Every part asked for.
    fn lots(&self) -> impl Iterator<Item = &Lot> {
        let wanted = Part::ALL.into_iter().filter(|part| self.wanted.has(*part));
        wanted.filter_map(|part| self.lot(part))
    }

    /// How many files would be brought back, and how large they are.
    #[must_use]
    pub fn asked_for(&self) -> (usize, u64) {
        self.lots().fold((0, 0), |(files, bytes), lot| (files + lot.files.len(), bytes + lot.bytes))
    }

    fn route(&self) -> Option<Route> {
        Some(Route { backup: self.backup.clone()?, library: self.library.clone()? })
    }

    /// Asks for a part or leaves it out, which gives nothing to do.
    const fn want(&mut self, part: Part, on: bool) -> Option<Cmd> {
        self.wanted.set(part, on);
        None
    }

    /// The files asked for, and between which folders.
    fn order(&self) -> Option<(Route, Order)> {
        let asked = |part| self.lot(part).filter(|_| self.wanted.has(part));
        let files = |part| asked(part).into_iter().flat_map(|lot| lot.files.clone());
        let replacing = files(Part::Damaged).chain(files(Part::Changed)).collect();
        Some((self.route()?, Order { missing: files(Part::Missing).collect(), replacing }))
    }

    fn look(&self) -> Option<Look> {
        Some(Look { route: self.route()?, deep: self.deep })
    }

    /// Takes a folder, and forgets how the ones before it compared.
    fn take(&mut self, end: End, folder: PathBuf) {
        let place = match end {
            End::Backup => &mut self.backup,
            End::Library => &mut self.library,
        };
        *place = Some(folder);
        (self.found, self.deep, self.wanted) = (None, false, Wanted::default());
    }
}

#[cfg(test)]
mod tests;
