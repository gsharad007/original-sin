use std::collections::HashSet;
use std::path::PathBuf;

use sin_catalog::shares::Shares;
use sin_catalog::{Albums, Entry};
use sin_library::organise::Outcome;

use super::{Identity, Running, Said, report, taken};
use crate::app::library::{Cmd, Library};
use crate::app::tasks::Kind;

/// Where a file is and where it goes.
type Move = (PathBuf, PathBuf);

impl Library {
    /// Moves photos in the catalog at once, setting aside the moves it
    /// refuses as something is already there.
    pub(super) fn relocate_now(&mut self, moves: Vec<Move>, verb: &'static str) -> Vec<Move> {
        let (moves, refused) = self.relocate_all(moves);
        let refused = refused.into_iter().map(|(from, to)| (from, taken(&to))).collect();
        self.organising.running = Some(Running::Relocate { moves: moves.clone(), verb, refused });
        moves
    }

    /// Gives photos their new paths in the catalog, in the albums undo would
    /// put back and in what shared albums sent and received. Gives the moves
    /// made, and those the catalog refuses.
    fn relocate_all(&mut self, moves: Vec<Move>) -> (Vec<Move>, Vec<Move>) {
        let mut relocated = self.catalog.relocate(moves, &mut self.overview);
        self.history.move_on(&mut relocated.moves);
        self.shares.follow(&relocated.moves);
        (relocated.made, relocated.refused)
    }

    /// The albums and how they are shared, to tell later what changed.
    pub(super) fn albums_now(&self) -> (Albums, Shares) {
        (self.catalog.albums.clone(), self.shares.clone())
    }

    /// Takes binned photos out, keeping the focus and viewer on a photo
    /// that stays. Positions change, so undo starts afresh.
    pub(super) fn forget_photos(&mut self, photos: &[PathBuf]) -> Vec<(Entry, Vec<String>)> {
        let gone: HashSet<&PathBuf> = photos.iter().collect();
        let next = self.next_staying(|entry| gone.contains(&entry.facts.path));
        let removed = self.catalog.remove(photos);
        self.went(next, removed)
    }

    /// Counts what is left once these photos went, and focuses and views
    /// `next`, a photo or copy that stayed. Gives them back.
    pub(super) fn went(
        &mut self,
        next: Option<Identity>,
        removed: Vec<(Entry, Vec<String>)>,
    ) -> Vec<(Entry, Vec<String>)> {
        let gone: Vec<Entry> = removed.iter().map(|(entry, _)| entry.clone()).collect();
        self.catalog.count_change(&mut self.overview, (&gone, &[]));
        self.moved_on(next);
        removed
    }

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
    pub(super) fn next_staying(&self, going: impl Fn(&Entry) -> bool) -> Option<Identity> {
        let staying = |at: &&usize| self.catalog.get(**at).is_some_and(|e| !going(e));
        let from = self.current().and_then(|at| self.standing(at)?.step(0));
        let (before, after) = self.shown.split_at(from.unwrap_or(0).min(self.shown.len()));
        let next = after.iter().find(staying).or_else(|| before.iter().rev().find(staying));
        next.and_then(|&at| self.identity(at))
    }

    /// What finds the photo or copy at `at` again once positions change.
    pub(in crate::app::library) fn identity(&self, at: usize) -> Option<Identity> {
        self.catalog.get(at).map(|entry| (entry.path().to_path_buf(), entry.copy))
    }

    /// Saves what changed as files went elsewhere, and shows it. What was
    /// noticed while they were on their way is picked up once they are there.
    pub(super) fn after_files(
        &mut self,
        (albums, shares): &(Albums, Shares),
        mut commands: Vec<Cmd>,
    ) -> Vec<Cmd> {
        if self.shares != *shares {
            commands.extend(self.save_shares());
        }
        if self.catalog.albums != *albums
            && let Some(root) = self.root.clone()
        {
            commands.push(Cmd::SaveAlbums { root, albums: self.catalog.albums.clone() });
        }
        self.reselect();
        self.sync_drafts();
        commands.extend(self.regroup());
        commands.extend(self.picked_up_late());
        commands
    }

    /// Puts back what failed on disk and says how it went.
    pub(super) fn organised(&mut self, outcomes: &[Outcome]) -> Vec<Cmd> {
        self.tasks.finish(Kind::Organise);
        let mut failed: Vec<(PathBuf, String)> =
            outcomes.iter().filter_map(|(p, r)| r.clone().err().map(|e| (p.clone(), e))).collect();
        let done = outcomes.len() - failed.len();
        let as_it_is = failed.is_empty();
        let albums = self.albums_now();
        let said = self.undo_failed(&mut failed);
        self.notice = Some(report(said, done, &failed));
        if as_it_is { self.picked_up_late() } else { self.after_files(&albums, Vec::new()) }
    }

    /// Undoes in the catalog what did not happen on disk, adding the moves
    /// the catalog refused, and gives the words around the count.
    fn undo_failed(&mut self, failed: &mut Vec<(PathBuf, String)>) -> Said {
        let stayed: HashSet<PathBuf> = failed.iter().map(|(path, _)| path.clone()).collect();
        match self.organising.running.take() {
            Some(Running::Relocate { moves, verb, refused }) => {
                let stayed = moves.into_iter().filter(|(from, _)| stayed.contains(from));
                drop(self.relocate_all(stayed.map(|(from, to)| (to, from)).collect()));
                failed.extend(refused);
                (verb, "")
            }
            Some(Running::Trash(removed, said)) => {
                let back = removed.into_iter().filter(|(entry, _)| stayed.contains(entry.path()));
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
        let kept: Vec<Entry> = back.iter().map(|(entry, _)| entry.clone()).collect();
        self.catalog.restore(back);
        self.catalog.count_change(&mut self.overview, (&[], &kept));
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
        let shown = self.viewer.take().zip(at);
        self.viewer = shown.map(|(viewer, at)| crate::app::library::Viewer {
            at,
            compare: Vec::new(),
            ..viewer
        });
    }
}
