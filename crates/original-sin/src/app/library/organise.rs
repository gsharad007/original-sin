//! Moving, renaming and binning photos, each asked first.
//!
//! The catalog follows at once, so edits made while the files move go to
//! the new places, and anything that fails on disk is put back.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sin_catalog::{Entry, naming};
use sin_library::organise::{Job, Outcome};

use super::tools::Purpose;
use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// A job waiting for a yes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub job: Job,
    pub question: String,
    pub detail: &'static str,
    /// The button that says yes.
    pub action: &'static str,
}

/// The rename dialog: its photos in order, and the name pattern typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    pub photos: Vec<usize>,
    pub template: String,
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
            Msg::Template(text) => self.no_command(|library| {
                if let Some(renaming) = &mut library.organising.renaming {
                    renaming.template = text;
                }
            }),
            Msg::Trash => self.no_command(Self::ask_trash),
            Msg::VirtualCopy => self.make_copies(),
            Msg::Confirm => self.confirm(),
            Msg::Cancel => self.no_command(|library| {
                library.organising.ask = None;
                library.organising.renaming = None;
            }),
            Msg::Done(outcomes) => self.organised(&outcomes),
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

    /// Asks to move the chosen photos into `folder`, which must be in the
    /// library.
    pub(crate) fn ask_move(&mut self, folder: &Path) {
        let Some(root) = self.root.clone().filter(|_| self.ready()) else { return };
        let Some(inside) = self.library_place(&root, folder) else {
            self.notice = Some("Choose a folder inside the library or one added to it.".to_owned());
            return;
        };
        let photos = self.files_of(&self.in_order());
        let moves = self.moves_into(&photos, &inside);
        if moves.is_empty() {
            self.notice = Some("They are in that folder already.".to_owned());
            return;
        }
        let question = format!("Move {} to {}?", self.counted(&photos), place(&inside));
        let job = Job::Relocate(moves);
        self.organising.ask = Some(Ask { job, question, detail: SIDECARS, action: "Move" });
    }

    /// A folder as the library knows it: its path inside the library's own
    /// folder, or its full path in a folder added to the library.
    fn library_place(&self, root: &Path, folder: &Path) -> Option<PathBuf> {
        if let Ok(inside) = folder.strip_prefix(root) {
            return (!hidden(inside)).then(|| inside.to_path_buf());
        }
        let added = self.folders.iter().any(|(added, _)| folder.starts_with(added));
        added.then(|| folder.to_path_buf())
    }

    /// Where each photo would go in `folder`, leaving out those already there.
    fn moves_into(&self, photos: &[usize], folder: &Path) -> Vec<(PathBuf, PathBuf)> {
        let paths = self.paths(photos).into_iter();
        let moves = paths.filter_map(|from| Some((folder.join(from.file_name()?), from)));
        moves.filter(|(to, from)| to != from).map(|(to, from)| (from, to)).collect()
    }

    fn ask_trash(&mut self) {
        if !self.ready() {
            return;
        }
        let (copies, photos): (Vec<usize>, Vec<usize>) = self
            .in_order()
            .iter()
            .partition(|&&at| self.catalog.get(at).is_some_and(Entry::is_copy));
        if photos.is_empty() {
            self.ask_forget(&copies);
            return;
        }
        let question = format!("Move {} to the trash?", self.counted(&photos));
        let job = Job::Trash(self.paths(&photos));
        self.organising.ask = Some(Ask { job, question, detail: TRASH, action: "Move to trash" });
    }

    fn open_rename(&mut self) {
        if !self.ready() {
            return;
        }
        let photos = self.files_of(&self.in_order());
        let template = match photos[..] {
            [one] => self.catalog.get(one).and_then(|e| e.path().file_stem()),
            _ => None,
        };
        let template =
            template.map_or_else(|| "{date}-{seq}".to_owned(), |s| s.to_string_lossy().into());
        self.organising.renaming = Some(Renaming { photos, template });
    }

    /// Each photo's path and the one the typed pattern gives it, keeping
    /// its extension. Files stacked with a photo take its new name, each
    /// with its own extension, so they stay together.
    pub fn new_names(&self) -> Vec<(PathBuf, PathBuf)> {
        let Some(renaming) = &self.organising.renaming else { return Vec::new() };
        let mut names = Vec::new();
        for (seq, &at) in renaming.photos.iter().enumerate() {
            let Some(entry) = self.catalog.get(at) else { continue };
            let extension = entry.path().extension().unwrap_or_default().to_string_lossy();
            let name = naming::file_name(&renaming.template, entry, seq + 1, &extension);
            let renamed = entry.path().with_file_name(name);
            for partner in self.with_partners(vec![at], false).into_iter().filter(|&p| p != at) {
                names.extend(self.catalog.get(partner).map(|partner| {
                    let extension = partner.path().extension().unwrap_or_default();
                    (partner.path().to_path_buf(), renamed.with_extension(extension))
                }));
            }
            names.push((entry.path().to_path_buf(), renamed));
        }
        names
    }

    /// Why the typed pattern cannot be used, if it cannot.
    pub fn rename_problem(&self) -> Option<String> {
        let names = self.new_names();
        let mut seen = HashSet::new();
        if let Some((_, twice)) = names.iter().find(|(_, to)| !seen.insert(to)) {
            let name = twice.file_name().unwrap_or_default().to_string_lossy();
            return Some(format!("Two photos would both be {name}. Add {{seq}} to number them."));
        }
        let taken = names.iter().find(|(from, to)| from != to && self.catalog.find(to).is_some());
        if let Some((_, to)) = taken {
            return Some(format!("{} is already in the library.", to.display()));
        }
        names.iter().all(|(from, to)| from == to).then(|| "Nothing would change.".to_owned())
    }

    fn confirm(&mut self) -> Vec<Cmd> {
        if let Some(why) = self.tasks.why_not(Kind::Organise) {
            self.notice = Some(why);
            return Vec::new();
        }
        let job = if self.organising.renaming.is_some() {
            if self.rename_problem().is_some() {
                return Vec::new();
            }
            let moves = self.new_names().into_iter().filter(|(from, to)| from != to);
            self.organising.renaming = None;
            Job::Relocate(moves.collect())
        } else {
            let Some(ask) = self.organising.ask.take() else { return Vec::new() };
            ask.job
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
        let albums = self.catalog.albums.clone();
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

    /// Moves photos in the catalog at once, setting aside the moves it
    /// refuses as something is already there.
    fn relocate_now(
        &mut self,
        moves: Vec<(PathBuf, PathBuf)>,
        verb: &'static str,
    ) -> Vec<(PathBuf, PathBuf)> {
        let (moves, refused): (Vec<_>, Vec<_>) = moves
            .into_iter()
            .partition(|(from, to)| self.catalog.relocate(from, to.clone()).is_some());
        let refused = refused.into_iter().map(|(from, to)| (from, taken(&to))).collect();
        self.organising.running = Some(Running::Relocate { moves: moves.clone(), verb, refused });
        moves
    }

    /// Takes binned photos out, keeping the focus and viewer on a photo
    /// that stays. Positions change, so undo starts afresh.
    fn forget_photos(&mut self, photos: &[PathBuf]) -> Vec<(Entry, Vec<String>)> {
        let gone: HashSet<&PathBuf> = photos.iter().collect();
        let next = self.next_staying(|entry| gone.contains(&entry.facts.path));
        let removed = self.catalog.remove(photos);
        self.moved_on(next);
        removed
    }

    /// Focuses and views `next`, a photo or copy that stayed, after others
    /// went.
    fn moved_on(&mut self, next: Option<Identity>) {
        let next = next.and_then(|(path, copy)| self.catalog.find_copy(&path, copy));
        self.history.clear();
        self.selected.clear();
        self.focus = next;
        self.anchor = next;
        self.details = None;
        self.retouch.leave_photo();
        self.faces.picked = None;
        self.view_at(next);
    }

    /// The shown photo after the current one that is not going, or else the
    /// nearest one before it.
    fn next_staying(&self, going: impl Fn(&Entry) -> bool) -> Option<Identity> {
        let staying = |at: &&usize| self.catalog.get(**at).is_some_and(|e| !going(e));
        let from = self.current().and_then(|at| self.shown.iter().position(|&s| s == at));
        let (before, after) = self.shown.split_at(from.unwrap_or(0));
        let next = after.iter().find(staying).or_else(|| before.iter().rev().find(staying));
        next.and_then(|&at| self.identity(at))
    }

    /// What finds the photo or copy at `at` again once positions change.
    fn identity(&self, at: usize) -> Option<Identity> {
        self.catalog.get(at).map(|entry| (entry.path().to_path_buf(), entry.copy))
    }

    fn after_files(&mut self, albums: &sin_catalog::Albums, mut commands: Vec<Cmd>) -> Vec<Cmd> {
        if self.catalog.albums != *albums
            && let Some(root) = self.root.clone()
        {
            commands.push(Cmd::SaveAlbums { root, albums: self.catalog.albums.clone() });
        }
        self.recount();
        self.reselect();
        self.sync_drafts();
        commands.extend(self.regroup());
        commands
    }

    /// Puts back what failed on disk and says how it went.
    fn organised(&mut self, outcomes: &[Outcome]) -> Vec<Cmd> {
        self.tasks.finish(Kind::Organise);
        let mut failed: Vec<(PathBuf, String)> =
            outcomes.iter().filter_map(|(p, r)| r.clone().err().map(|e| (p.clone(), e))).collect();
        let done = outcomes.len() - failed.len();
        let albums = self.catalog.albums.clone();
        let said = self.undo_failed(&mut failed);
        self.notice = Some(report(said, done, &failed));
        self.after_files(&albums, Vec::new())
    }

    /// Undoes in the catalog what did not happen on disk, adding the moves
    /// the catalog refused, and gives the words around the count.
    fn undo_failed(&mut self, failed: &mut Vec<(PathBuf, String)>) -> Said {
        let failed_on =
            |path: &Path, failed: &[(PathBuf, String)]| failed.iter().any(|(f, _)| f == path);
        match self.organising.running.take() {
            Some(Running::Relocate { moves, verb, refused }) => {
                for (from, to) in moves.iter().filter(|(from, _)| failed_on(from, failed)) {
                    self.catalog.relocate(to, from.clone());
                }
                failed.extend(refused);
                (verb, "")
            }
            Some(Running::Trash(removed, said)) => {
                let back = removed.into_iter().filter(|(entry, _)| failed_on(entry.path(), failed));
                self.put_back(back.collect());
                said
            }
            None => ("Finished with", ""),
        }
    }

    /// Brings back photos the trash refused, keeping the focus where it is.
    fn put_back(&mut self, back: Vec<(Entry, Vec<String>)>) {
        if back.is_empty() {
            return;
        }
        let focus = self.focus.and_then(|at| self.identity(at));
        let viewing = self.viewer.as_ref().and_then(|v| self.identity(v.at));
        self.catalog.restore(back);
        self.selected.clear();
        let find = |(path, copy): Identity| self.catalog.find_copy(&path, copy);
        self.focus = focus.and_then(find);
        self.anchor = self.focus;
        if self.viewer.is_some() {
            self.view_at(viewing.and_then(find));
        }
    }

    /// Shows another photo in the viewer, or closes it when there is none.
    fn view_at(&mut self, at: Option<usize>) {
        match at {
            Some(at) => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.at = at;
                    viewer.compare.clear();
                }
            }
            None => self.viewer = None,
        }
    }
}

/// The words before and after the count: "Moved" 3 photos " to the trash".
type Said = (&'static str, &'static str);

/// A photo's path, with which virtual copy of it, or 0 for the photo.
type Identity = (PathBuf, u16);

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
