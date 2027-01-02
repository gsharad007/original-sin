//! Moving, renaming and binning photos, each asked first.
//!
//! The catalog follows at once, so edits made while the files move go to
//! the new places, and anything that fails on disk is put back.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sin_catalog::Entry;
use sin_library::organise::{Job, Outcome};

use super::tools::Purpose;
use super::{Cmd, Library};
use crate::app::tasks::Kind;

mod ask;

mod settle;
mod thrown;

/// What a yes does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Moves, renames or bins files.
    Files(Job),
    /// Rejects the spare copies.
    Spares,
}

/// A job waiting for a yes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub job: Asked,
    pub question: String,
    pub detail: &'static str,
    /// The button that says yes.
    pub action: &'static str,
}

/// The rename dialog: its photos in order, the name pattern typed, and what
/// it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    pub photos: Vec<usize>,
    pub template: String,
    /// Each photo's path and the one the pattern gives it.
    pub names: Vec<(PathBuf, PathBuf)>,
    /// Why the pattern cannot be used, if it cannot.
    pub problem: Option<String>,
}

/// A job on its way, with what puts things back if part of it fails.
#[derive(Debug)]
enum Running {
    Relocate {
        moves: Vec<(PathBuf, PathBuf)>,
        verb: &'static str,
        /// Moves the catalog turned down: something is already there.
        refused: Vec<(PathBuf, String)>,
    },
    /// Photos binned, or virtual copies removed, to come back if the
    /// trash refuses them; with the words for the report.
    Trash(Vec<(Entry, Vec<String>)>, Said),
}

#[derive(Debug, Default)]
pub struct Organising {
    pub ask: Option<Ask>,
    pub renaming: Option<Renaming>,
    running: Option<Running>,
}

impl Organising {
    /// Whether a dialog is open, so keys go to it alone.
    #[must_use]
    pub const fn asking(&self) -> bool {
        self.ask.is_some() || self.renaming.is_some()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    /// Choose a folder to move the chosen photos into.
    Move,
    Rename,
    Template(String),
    Trash,
    /// Put back chosen photos that a phone threw away.
    PutBack,
    /// Choose those on show that no photo in use is.
    ChooseLost,
    /// Make a virtual copy of each chosen photo.
    VirtualCopy,
    Confirm,
    Cancel,
    Done(Vec<Outcome>),
}

const SIDECARS: &str = "Their sidecars go with them. Nothing already there is replaced.";
const TRASH: &str =
    "Their sidecars and virtual copies go too. You can put them back from the system's trash.";

impl Library {
    pub(super) fn organise(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Move => {
                self.ready().then_some(Cmd::PickFolder(Purpose::MoveTo)).into_iter().collect()
            }
            Msg::Rename => self.no_command(Self::open_rename),
            Msg::Template(text) => self.no_command(|library| library.name_by(text)),
            Msg::Trash => self.no_command(Self::ask_trash),
            Msg::PutBack => self.no_command(Self::ask_put_back),
            Msg::ChooseLost => self.no_command(Self::choose_lost),
            Msg::VirtualCopy => self.make_copies(),
            Msg::Confirm => self.confirm(),
            Msg::Cancel => self.no_command(|library| {
                library.organising.ask = None;
                library.organising.renaming = None;
            }),
            Msg::Done(outcomes) => self.organised(&outcomes),
        }
    }

    fn name_by(&mut self, template: String) {
        if let Some(renaming) = self.organising.renaming.take() {
            self.rename_as(renaming.photos, template);
        }
    }

    /// Whether there are photos to work on and nothing else moving.
    fn ready(&self) -> bool {
        self.root.is_some() && self.organising.running.is_none() && !self.targets().is_empty()
    }

    /// The chosen photos in the order they are shown.
    fn in_order(&self) -> Vec<usize> {
        let chosen: HashSet<usize> = self.targets().into_iter().collect();
        let mut ordered: Vec<usize> =
            self.shown.iter().copied().filter(|at| chosen.contains(at)).collect();
        let shown: HashSet<usize> = ordered.iter().copied().collect();
        let mut rest: Vec<usize> = chosen.difference(&shown).copied().collect();
        rest.sort_unstable();
        ordered.extend(rest);
        ordered
    }

    /// The photos' paths, with the files stacked with them.
    fn paths(&self, photos: &[usize]) -> Vec<PathBuf> {
        let stacked = self.with_partners(photos.to_vec(), false);
        let entries = stacked.iter().filter_map(|&at| self.catalog.get(at));
        entries.map(|entry| entry.path().to_path_buf()).collect()
    }

    /// The photos' files: a virtual copy's photo in its place, each once.
    fn files_of(&self, photos: &[usize]) -> Vec<usize> {
        let mut seen = HashSet::new();
        let files = photos.iter().filter_map(|&at| self.catalog.original_of(at));
        files.filter(|&at| seen.insert(at)).collect()
    }

    /// "beach.jpg" for one photo, "3 photos" for more.
    fn counted(&self, photos: &[usize]) -> String {
        match photos {
            [one] => self.catalog.get(*one).map(Entry::name).unwrap_or_default(),
            many => format!("{} photos", many.len()),
        }
    }

    fn confirm(&mut self) -> Vec<Cmd> {
        if let Some(why) = self.tasks.why_not(Kind::Organise) {
            self.notice = Some(why);
            return Vec::new();
        }
        let job = if let Some(renaming) = &self.organising.renaming {
            if renaming.problem.is_some() {
                return Vec::new();
            }
            let renaming = self.organising.renaming.take().into_iter();
            let moves = renaming.flat_map(|renaming| renaming.names);
            Job::Relocate(moves.filter(|(from, to)| from != to).collect())
        } else {
            match self.organising.ask.take().map(|ask| ask.job) {
                Some(Asked::Files(job)) => job,
                Some(Asked::Spares) => return self.reject_spares(),
                None => return Vec::new(),
            }
        };
        let renaming = matches!(&job, Job::Relocate(moves) if moves.iter().all(same_folder));
        self.start_job(job, if renaming { "Renamed" } else { "Moved" })
    }

    /// Changes the catalog as the job will change the files, then asks for
    /// the job and the albums it touched.
    fn start_job(&mut self, job: Job, verb: &'static str) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        self.tasks.start_named(Kind::Organise, job_name(&job, verb), 0);
        // WHY: files leaving the catalog move the sorted photos out of place
        self.sorting = None;
        let albums = self.albums_now();
        let job = match job {
            Job::Relocate(moves) => Job::Relocate(self.relocate_now(moves, verb)),
            Job::Trash(photos) => {
                let removed = self.forget_photos(&photos);
                self.organising.running = Some(Running::Trash(removed, ("Moved", " to the trash")));
                Job::Trash(photos)
            }
            Job::Forget(copies) => {
                let removed = self.forget_copies(&copies);
                let said = ("Removed the virtual copies of", "");
                self.organising.running = Some(Running::Trash(removed, said));
                Job::Forget(copies)
            }
        };
        self.after_files(&albums, vec![Cmd::Organise { root, job }])
    }
}

/// The words before and after the count: "Moved" 3 photos " to the trash".
type Said = (&'static str, &'static str);

/// A photo's path, with which virtual copy of it, or 0 for the photo.
pub(super) type Identity = (PathBuf, u16);

/// "Moved 3 photos." with the first failure, if any.
fn report((verb, tail): Said, done: usize, failed: &[(PathBuf, String)]) -> String {
    let photos = if done == 1 { "photo" } else { "photos" };
    let mut notice = format!("{verb} {done} {photos}{tail}.");
    if let Some((path, why)) = failed.first() {
        _ = write!(notice, " {} could not be: {} ({why}).", failed.len(), path.display());
    }
    notice
}

fn taken(path: &Path) -> String {
    format!("{} is already in the library", path.display())
}

/// How the dialog names a folder in the library.
fn place(folder: &Path) -> String {
    if folder.as_os_str().is_empty() {
        "the top of the library".to_owned()
    } else {
        folder.display().to_string()
    }
}

fn same_folder((from, to): &(PathBuf, PathBuf)) -> bool {
    from.parent() == to.parent()
}

/// The app's own folder in the library, which photos stay out of.
fn hidden(folder: &Path) -> bool {
    folder.components().next().is_some_and(|first| first.as_os_str() == ".original-sin")
}

/// What the status line calls a job while it runs.
fn job_name(job: &Job, verb: &str) -> &'static str {
    match job {
        Job::Trash(_) => "Moving to the trash",
        Job::Forget(_) => "Removing virtual copies",
        Job::Relocate(_) if verb == "Renamed" => "Renaming files",
        Job::Relocate(_) => Kind::Organise.name(),
    }
}

mod copies;
#[cfg(test)]
mod tests;
