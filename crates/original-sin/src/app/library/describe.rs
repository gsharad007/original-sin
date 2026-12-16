//! Searching by description: every photo looked at once by a model on
//! this computer, then ranked by how alike it is to what is typed.
//!
//! With Describe on, the search's plain words are read as a description
//! (`kids on a beach at sunset`) and its filters (`year:2023`,
//! `rating>=3`) still apply. The photos most like the description are
//! shown, best first.

use std::path::PathBuf;

use sin_catalog::Query;
use sin_core::ContentHash;
use sin_library::points::Points;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// How far below the best match a photo may be and still be shown.
pub(crate) const KEPT: f32 = 0.07;

/// Photos to look at, skipping those looked at before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
}

#[derive(Debug)]
pub enum Msg {
    /// Look at every photo not looked at yet.
    Learn,
    /// Every photo's point so far, or why looking stopped.
    Learnt(Result<Points, String>),
    /// Read the search's words as a description, or as words again.
    Switch(bool),
    /// A description's point, worked out in the background.
    Read { text: String, point: Vec<f32> },
    /// Why a description could not be read.
    Unread(String),
}

impl Library {
    pub(super) fn describe(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Learn => self.learn(),
            Msg::Learnt(learnt) => self.no_command(|library| library.learnt(learnt)),
            Msg::Switch(on) => self.switch(on),
            Msg::Read { text, point } => self.no_command(|library| {
                if library.describing().as_deref() == Some(text.as_str()) {
                    library.description = Some((text, point));
                    library.reselect();
                }
            }),
            Msg::Unread(why) => self.no_command(|library| {
                library.notice = Some(why);
                library.by_description = false;
                library.reselect();
            }),
        }
    }

    fn learn(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = self.catalog.files();
        let wanted = entries.filter(|entry| self.points.needs(entry.facts.content));
        let photos: Vec<_> = wanted.map(|e| (e.path().to_path_buf(), e.facts.content)).collect();
        if photos.is_empty() {
            self.notice = Some("Every photo has been looked at.".to_owned());
            return Vec::new();
        }
        self.start(Kind::Learn, photos.len(), Cmd::Look(Look { root, photos }))
    }

    fn learnt(&mut self, learnt: Result<Points, String>) {
        self.tasks.finish(Kind::Learn);
        match learnt {
            Ok(points) => {
                self.points = points;
                self.catalog.forget_likeness();
                self.notice = Some(
                    "Photos can be found by description: turn on Describe beside the search box. \
                        Birthdays, sunsets, screenshots and more are now under Things."
                        .to_owned(),
                );
                self.see_things();
            }
            Err(why) => self.notice = Some(why),
        }
    }

    fn switch(&mut self, on: bool) -> Vec<Cmd> {
        if on && self.points.is_empty() {
            self.notice = Some(
                "First let the app look at the photos: Tools \u{203a} Learn to search by description."
                    .to_owned(),
            );
            return Vec::new();
        }
        self.by_description = on;
        self.description = None;
        self.reselect();
        if on { self.read_search() } else { vec![Cmd::Read(None)] }
    }

    /// The description the search box holds, with Describe on.
    pub fn describing(&self) -> Option<String> {
        let words = Query::parse(&self.query).words();
        (self.by_description && !words.is_empty()).then_some(words)
    }

    /// Asks for the description's point if it has not been worked out.
    pub(super) fn read_search(&self) -> Vec<Cmd> {
        let Some(words) = self.describing() else { return Vec::new() };
        let known = self.description.as_ref().is_some_and(|(text, _)| *text == words);
        if known { Vec::new() } else { vec![Cmd::Read(Some(words))] }
    }

    /// The photos the query's filters pass, most like its description
    /// first, leaving out those far below the best. Until the
    /// description's point comes back, what was shown stays.
    pub(super) fn described(&self, query: &Query, words: &str) -> Vec<usize> {
        let Some((_, point)) = self.description.as_ref().filter(|(text, _)| text == words) else {
            return self.shown.clone();
        };
        let chosen = self.catalog.select(&self.collection, &query.without_words(), self.sort);
        let entries = self.catalog.entries();
        let mut scored: Vec<(usize, f32)> = chosen
            .into_iter()
            .filter_map(|at| {
                Some((at, self.points.get(entries.get(at)?.facts.content)?.likeness(point)))
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let best = scored.first().map_or(0.0, |(_, score)| *score);
        scored
            .into_iter()
            .take_while(|(_, score)| *score >= best - KEPT)
            .map(|(at, _)| at)
            .collect()
    }
}

#[cfg(test)]
mod tests;
