//! Folders added to the library from elsewhere, such as a second disk, and
//! photos that arrive in, or leave, any of its folders while it is open.
//!
//! Photos in an added folder stay where they are and are shown with the
//! rest. The shell watches every folder of the open library; when photos
//! come or go, the library is read again (quickly, as what is known is
//! cached) and says how many.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use sin_library::Retold;

use super::tools::Purpose;
use super::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text::photos as photos_of;

/// What is said of a folder that has gone, after its name.
const AWAY: &str = "is not there, so its photos are shown as they were last read. What you say \
    of them is written once it is back.";

fn left_alone(away: usize) -> String {
    let are = if away == 1 { "is" } else { "are" };
    format!("{} {are} on a disk not plugged in, so left alone.", photos_of(away))
}

/// Screen-size copies of the photos in added folders, to look at while
/// their disk is away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Large {
    pub on: bool,
    /// What they take.
    pub usage: sin_imaging::thumbs::Usage,
}

#[derive(Debug)]
pub enum Msg {
    /// Ask for a folder to add.
    Add,
    /// Take a folder out of the library; its files stay where they are.
    Remove(PathBuf),
    /// The folders were changed, or why they could not be.
    Changed(Result<Vec<PathBuf>, String>),
    /// Photos arrived in, or left, the library's folders, or were written
    /// over.
    Noticed,
    /// These sidecars or records of the library were written.
    Written(Vec<PathBuf>),
    /// What those of the library in this folder say now.
    Retold(PathBuf, Vec<PathBuf>, Box<Retold>),
}

impl Library {
    pub(super) fn folders(&mut self, msg: Msg) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        match msg {
            Msg::Add => vec![Cmd::PickFolder(Purpose::AddFolder)],
            Msg::Remove(folder) => vec![Cmd::RemoveFolder { root, folder }],
            Msg::Changed(Ok(_)) => self.read_again(),
            Msg::Changed(Err(why)) => self.no_command(|library| library.notice = Some(why)),
            Msg::Noticed => self.pick_up(root),
            Msg::Written(files) => Self::retell(root, files),
            Msg::Retold(of, files, told) if of == root => self.retold(root, (files, *told)),
            Msg::Retold(..) => Vec::new(),
        }
    }

    /// Adds the folder chosen to the library.
    pub(super) fn add_folder(&self, folder: PathBuf) -> Vec<Cmd> {
        self.root.clone().map(|root| Cmd::AddFolder { root, folder }).into_iter().collect()
    }

    /// Reads the library again to take in photos that came or went, now
    /// or, if other work is in the way, once reading it next finishes.
    pub(super) fn pick_up(&mut self, root: PathBuf) -> Vec<Cmd> {
        let busy = self.tasks.is_running(Kind::Open) || self.tasks.clash(Kind::Open).is_some();
        if !self.is_open() || busy {
            self.noticed = true;
            return Vec::new();
        }
        self.arriving = Some(self.catalog.len());
        self.open(root)
    }

    /// Picks up what was noticed while the library was being read.
    pub(super) fn picked_up_late(&mut self) -> Vec<Cmd> {
        match self.root.clone() {
            Some(root) if std::mem::take(&mut self.noticed) => self.pick_up(root),
            _ => Vec::new(),
        }
    }

    /// What to say of an added folder that has gone, as when its disk is
    /// unplugged, or is back.
    pub(super) fn disks_told(&self, now: &[(PathBuf, bool)]) -> Option<String> {
        let away: Vec<&PathBuf> =
            self.folders.iter().filter(|(_, here)| !here).map(|(folder, _)| folder).collect();
        let (folder, here) = now.iter().find(|(folder, here)| away.contains(&folder) == *here)?;
        let says = if *here { "is back." } else { AWAY };
        Some(format!("{} {says}", folder.display()))
    }

    /// Whether the photo is in an added folder that is not there now, such
    /// as one on a disk not plugged in.
    #[must_use]
    pub fn is_away(&self, path: &Path) -> bool {
        self.folders.iter().any(|(folder, here)| !here && path.starts_with(folder))
    }

    /// Those of these photos whose files are there to be moved or binned,
    /// saying so if some or all are not.
    pub(super) fn at_hand(&mut self, photos: Vec<usize>) -> Vec<usize> {
        let away = |at: &usize| self.catalog.get(*at).is_some_and(|e| self.is_away(e.path()));
        let (away, here): (Vec<usize>, Vec<usize>) = photos.into_iter().partition(away);
        if !away.is_empty() {
            self.notice = Some(left_alone(away.len()));
        }
        here
    }

    /// Says how many photos came or went since `before`, if any did.
    pub(super) fn arrived(&mut self, before: usize) {
        let did = match self.catalog.len().cmp(&before) {
            Ordering::Greater => "arrived in",
            Ordering::Less => "left",
            Ordering::Equal => return,
        };
        let photos = photos_of(self.catalog.len().abs_diff(before));
        self.notice = Some(format!("{photos} {did} the library's folders."));
    }

    /// Asks the shell to watch every folder of the library, when they
    /// changed since it was last asked.
    pub(super) fn watch(&mut self) -> Option<Cmd> {
        let root = self.root.clone()?;
        let added = self.folders.iter().map(|(folder, _)| folder.clone());
        let all: Vec<PathBuf> = std::iter::once(root).chain(added).collect();
        (all != self.watching).then(|| {
            self.watching.clone_from(&all);
            Cmd::Watch(all)
        })
    }
}

#[cfg(test)]
mod tests;
