//! Help choosing which photos to keep: photos judged in the background
//! for blur and shut eyes, and bursts with the best of each.

use std::collections::HashSet;
use std::path::PathBuf;

use sin_catalog::{Collection, Edit, Entry, Flag};
use sin_core::ContentHash;
use sin_sight::quality::Qualities;

use super::history::Step;
use super::{Cmd, Library, plural};
use crate::app::tasks::Kind;

/// Photos to judge, skipping those judged before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judging {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
    pub known: Qualities,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    Judge,
    Done(Result<Qualities, String>),
    /// Reject every photo shown of each burst but the best, leaving those
    /// the user has picked or rejected.
    KeepBest,
}

impl Library {
    pub(super) fn judging(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Judge => self.judge(),
            Msg::Done(judged) if self.tasks.is_running(Kind::Judging) => {
                self.no_command(|library| library.judged(judged))
            }
            // WHY: judging abandoned when another library opened
            Msg::Done(_) => Vec::new(),
            Msg::KeepBest => self.keep_best(),
        }
    }

    /// Whether the photo has yet to be judged.
    fn needs_judging(&self, entry: &Entry) -> bool {
        !entry.is_video() && self.qualities.needs(entry.facts.content)
    }

    /// Whether every photo has been judged for blur and shut eyes.
    #[must_use]
    pub fn is_judged(&self) -> bool {
        !self.catalog.files().any(|entry| self.needs_judging(entry))
    }

    fn judge(&mut self) -> Vec<Cmd> {
        let done = "Every photo has been judged.";
        let Some((root, photos)) = self.unworked(Self::needs_judging, done) else {
            return Vec::new();
        };
        let judging = Judging { root, photos, known: self.qualities.clone() };
        self.start(Kind::Judging, judging.photos.len(), Cmd::Judge(judging))
    }

    fn judged(&mut self, judged: Result<Qualities, String>) {
        self.tasks.finish(Kind::Judging);
        match judged {
            Ok(qualities) => {
                self.qualities = qualities;
                self.catalog.judge(|content| self.qualities.get(content));
                self.recount();
                self.reselect();
                let o = &self.overview;
                self.notice = Some(format!(
                    "{} blurry, {} with eyes shut, {} in bursts.",
                    plural(o.blurry, "photo looks", "photos look"),
                    o.closed_eyes,
                    o.in_bursts
                ));
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// The photos shown of each burst but its best, if that is shown too,
    /// with the files stacked with them; and how many of the bursts shown
    /// have no best yet, as not all their photos were judged.
    fn burst_rest(&self) -> (Vec<usize>, usize) {
        let shown: HashSet<usize> = self.shown.iter().copied().collect();
        let is_shown = |at: &usize| shown.contains(at) && !self.is_rejected(*at);
        let bursts = self.catalog.bursts().iter().filter(|burst| burst.iter().any(is_shown));
        let (judged, not_yet): (Vec<_>, Vec<_>) = bursts.partition(|b| self.best_in(b).is_some());
        let best_shown = |burst: &[usize]| self.best_in(burst).is_some_and(|at| shown.contains(at));
        let rest = judged.into_iter().filter(|burst| best_shown(burst)).flatten().copied();
        let rest = rest.filter(|at| shown.contains(at) && self.is_left_over(*at));
        (self.with_partners(rest.collect(), false), not_yet.len())
    }

    /// The best photo of a burst, once all of it was judged.
    fn best_in<'a>(&self, burst: &'a [usize]) -> Option<&'a usize> {
        burst.iter().find(|at| self.best_shots.contains(at))
    }

    fn is_rejected(&self, at: usize) -> bool {
        self.catalog.get(at).is_some_and(Entry::is_rejected)
    }

    /// Whether a photo of a burst is not its best, nor flagged by the user.
    fn is_left_over(&self, at: usize) -> bool {
        let flag = self.catalog.get(at).map(|entry| entry.meta.flag);
        flag == Some(Flag::Unflagged) && !self.best_shots.contains(&at)
    }

    /// Shows the bursts, and rejects the rest of each.
    fn keep_best(&mut self) -> Vec<Cmd> {
        self.collection = Collection::Bursts;
        self.reselect();
        let (rest, not_yet) = self.burst_rest();
        let changed = self.catalog.apply(&rest, &Edit::Flag(Flag::Rejected));
        self.notice = Some(told(changed.len(), not_yet));
        self.remember(Step::metas(changed))
    }
}

/// How many photos were rejected, and how many bursts left alone.
fn told(rejected: usize, not_yet: usize) -> String {
    let rejected = plural(rejected, "photo", "photos");
    let bursts = plural(not_yet, "burst was", "bursts were");
    let left = if not_yet == 0 { String::new() } else { format!(" {bursts} {LEFT}") };
    format!("Rejected {rejected}, keeping the best of each burst.{left}")
}

const LEFT: &str = "left alone until all their photos are judged: Tools \u{203a} \
                    Find blurry photos, shut eyes and bursts.";

#[cfg(test)]
mod tests;
