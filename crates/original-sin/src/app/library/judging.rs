//! Help choosing which photos to keep: photos judged in the background
//! for blur and shut eyes, and bursts with the best of each.

use std::path::PathBuf;

use sin_catalog::{Collection, Edit, Flag};
use sin_core::ContentHash;
use sin_library::quality::Qualities;

use super::history::Step;
use super::{Cmd, Library};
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
    /// Reject every photo of each burst but the best, leaving those the
    /// user has picked or rejected.
    KeepBest,
}

impl Library {
    pub(super) fn judging(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Judge => self.judge(),
            Msg::Done(judged) if self.tasks.is_running(Kind::Judging) => {
                self.no_command(|library| library.judged(judged))
            }
            // From judging since abandoned for another library.
            Msg::Done(_) => Vec::new(),
            Msg::KeepBest => self.keep_best(),
        }
    }

    fn judge(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = self.catalog.entries().iter().filter(|entry| !entry.is_video());
        let wanted = entries.filter(|entry| self.qualities.needs(entry.facts.content));
        let photos: Vec<_> = wanted.map(|e| (e.path().to_path_buf(), e.facts.content)).collect();
        if photos.is_empty() {
            self.notice = Some("Every photo has been judged.".to_owned());
            return Vec::new();
        }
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

    /// The unjudged photos of each burst but its best, with the files
    /// stacked with them: a raw file or Live Photo video follows the photo
    /// it is kept with.
    fn burst_rest(&self) -> Vec<usize> {
        let best = self.catalog.best_of_bursts();
        let entries = self.catalog.entries();
        let partner =
            |at: &usize| !self.separate_pairs && self.catalog.stacks().cover_of(*at).is_some();
        let rest = self.catalog.bursts().into_iter().flatten();
        let rest = rest
            .filter(|at| !best.contains(at) && entries[*at].meta.flag == Flag::Unflagged)
            .filter(|at| !partner(at));
        self.with_partners(rest.collect(), false)
    }

    fn keep_best(&mut self) -> Vec<Cmd> {
        let rest = self.burst_rest();
        let changed = self.catalog.apply(&rest, &Edit::Flag(Flag::Rejected));
        self.notice = Some(format!(
            "Rejected {}, keeping the best of each burst.",
            plural(changed.len(), "photo", "photos")
        ));
        self.collection = Collection::Bursts;
        self.reselect();
        self.remember(Step::metas(changed))
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
mod tests;
