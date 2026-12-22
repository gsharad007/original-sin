use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sin_catalog::Entry;
use sin_library::organise::Outcome;

use super::{Identity, Running, Said, report, taken};
use crate::app::library::{Cmd, Library};
use crate::app::tasks::Kind;

impl Library {
    /// Moves photos in the catalog at once, setting aside the moves it
    /// refuses as something is already there.
    pub(super) fn relocate_now(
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
    pub(super) fn forget_photos(&mut self, photos: &[PathBuf]) -> Vec<(Entry, Vec<String>)> {
        let gone: HashSet<&PathBuf> = photos.iter().collect();
        let next = self.next_staying(|entry| gone.contains(&entry.facts.path));
        let removed = self.catalog.remove(photos);
        self.moved_on(next);
        removed
    }

    /// Focuses and views `next`, a photo or copy that stayed, after others
    /// went.
    pub(super) fn moved_on(&mut self, next: Option<Identity>) {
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
    pub(super) fn next_staying(&self, going: impl Fn(&Entry) -> bool) -> Option<Identity> {
        let staying = |at: &&usize| self.catalog.get(**at).is_some_and(|e| !going(e));
        let from = self.current().and_then(|at| self.shown.iter().position(|&s| s == at));
        let (before, after) = self.shown.split_at(from.unwrap_or(0));
        let next = after.iter().find(staying).or_else(|| before.iter().rev().find(staying));
        next.and_then(|&at| self.identity(at))
    }

    /// What finds the photo or copy at `at` again once positions change.
    pub(in crate::app::library) fn identity(&self, at: usize) -> Option<Identity> {
        self.catalog.get(at).map(|entry| (entry.path().to_path_buf(), entry.copy))
    }

    pub(super) fn after_files(
        &mut self,
        albums: &sin_catalog::Albums,
        mut commands: Vec<Cmd>,
    ) -> Vec<Cmd> {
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
    pub(super) fn organised(&mut self, outcomes: &[Outcome]) -> Vec<Cmd> {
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
