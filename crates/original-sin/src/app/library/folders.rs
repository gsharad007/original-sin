//! Folders added to the library from elsewhere, such as a second disk, and
//! photos that arrive in, or leave, any of its folders while it is open.
//!
//! Photos in an added folder stay where they are and are shown with the
//! rest. The shell watches every folder of the open library; when photos
//! come or go, the library is read again (quickly, as what is known is
//! cached) and says how many.

use std::cmp::Ordering;
use std::path::PathBuf;

use super::tools::Purpose;
use super::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text::photos;

#[derive(Debug)]
pub enum Msg {
    /// Ask for a folder to add.
    Add,
    /// Take a folder out of the library; its files stay where they are.
    Remove(PathBuf),
    /// The folders were changed, or why they could not be.
    Changed(Result<Vec<PathBuf>, String>),
    /// Photos arrived in, or left, the library's folders.
    Noticed,
}

impl Library {
    pub(super) fn folders(&mut self, msg: Msg) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        match msg {
            Msg::Add => vec![Cmd::PickFolder(Purpose::AddFolder)],
            Msg::Remove(folder) => vec![Cmd::RemoveFolder { root, folder }],
            Msg::Changed(Ok(_)) => self.open(root),
            Msg::Changed(Err(why)) => self.no_command(|library| library.notice = Some(why)),
            Msg::Noticed => self.pick_up(root),
        }
    }

    /// Adds the folder chosen to the library.
    pub(super) fn add_folder(&self, folder: PathBuf) -> Vec<Cmd> {
        self.root.clone().map(|root| Cmd::AddFolder { root, folder }).into_iter().collect()
    }

    /// Reads the library again to take in photos that came or went, now
    /// or, if other work is in the way, once reading it next finishes.
    fn pick_up(&mut self, root: PathBuf) -> Vec<Cmd> {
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

    /// Says how many photos came or went since `before`, if any did.
    pub(super) fn arrived(&mut self, before: usize) {
        let now = self.catalog.len();
        let said = match now.cmp(&before) {
            Ordering::Greater => {
                format!("{} arrived in the library's folders.", photos(now - before))
            }
            Ordering::Less => format!("{} left the library's folders.", photos(before - now)),
            Ordering::Equal => return,
        };
        self.notice = Some(said);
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
