//! Choosing what to look at: collections, search, order and selection.

use std::collections::BTreeSet;

use sin_catalog::{Collection, SortKey};
use sin_core::Place;

use super::{Library, THUMB_SIZES};
use crate::app::library::Field;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub at: usize,
    pub toggle: bool,
    pub range: bool,
}

impl Click {
    #[must_use]
    pub const fn plain(at: usize) -> Self {
        Self { at, toggle: false, range: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Show(Collection),
    Search(String),
    SortBy(SortKey),
    Reverse,
    ThumbSize(f32),
    Click(Click),
    /// Goes to a photo, and chooses it no more or less than it was.
    Focus(usize),
    /// Goes on to a photo, in the viewer if it is open.
    GoOn(usize),
    SelectAll,
    SelectNone,
    /// Shows RAW+JPEG pairs and Live Photos as separate files, or as one.
    SeparatePairs(bool),
    /// Shows only the best and most varied of the photos, or all of them.
    Highlights(bool),
}

/// Whether a message changes which photos are shown, or their order.
const fn reshows(msg: &Msg) -> bool {
    matches!(
        msg,
        Msg::Show(_)
            | Msg::Search(_)
            | Msg::SortBy(_)
            | Msg::Reverse
            | Msg::SeparatePairs(_)
            | Msg::Highlights(_)
    )
}

impl Library {
    pub(super) fn browse(&mut self, msg: Msg) {
        let reshow = reshows(&msg);
        match msg {
            Msg::Click(click) => self.click(click),
            Msg::Focus(at) => {
                self.focus = Some(at);
                self.sync_drafts();
            }
            Msg::GoOn(at) if self.viewer.is_some() => self.jump(Some(at)),
            Msg::GoOn(at) => self.click(Click::plain(at)),
            Msg::SelectAll => self.selected = self.shown.iter().copied().collect(),
            Msg::SelectNone => self.selected.clear(),
            other => self.show_as(other),
        }
        if reshow {
            self.reselect();
        }
    }

    /// The collection, search, order, size and grouping the grid shows.
    fn show_as(&mut self, msg: Msg) {
        match msg {
            Msg::Show(collection) => self.enter(collection),
            Msg::Search(query) => {
                self.query = query;
                self.viewer = None;
            }
            Msg::SortBy(key) => self.sort.key = key,
            Msg::Reverse => self.sort.descending = !self.sort.descending,
            Msg::ThumbSize(size) => self.thumb_size = size.clamp(THUMB_SIZES.0, THUMB_SIZES.1),
            Msg::SeparatePairs(apart) => self.separate_pairs = apart,
            Msg::Highlights(on) => self.highlights = on.then_some(0),
            _ => {}
        }
    }

    /// Opens a collection, copies with the best of each as it is by now.
    fn enter(&mut self, collection: Collection) {
        if collection == Collection::Duplicates {
            self.catalog.rank_copies();
        }
        self.collection = collection;
        self.viewer = None;
        self.faces.chosen = None;
    }

    /// Works out the shown photos again, keeping the selection that is still shown.
    pub(crate) fn reselect(&mut self) {
        self.show_again();
        self.answer_question();
        self.arranged += 1;
        let mut visible = vec![false; self.catalog.entries().len()];
        for &at in &self.shown {
            visible.get_mut(at).into_iter().for_each(|seen| *seen = true);
        }
        let is_visible = |at: &usize| visible.get(*at).is_some_and(|seen| *seen);
        self.selected.retain(is_visible);
        if !self.focus.as_ref().is_some_and(is_visible) {
            self.focus = self.shown.first().copied();
            self.anchor = self.focus;
            self.sync_drafts();
        }
        self.best_shots = match self.collection {
            Collection::Bursts => self.catalog.best_of_bursts(self.separate_pairs),
            Collection::Duplicates => self.catalog.copies().best(),
            _ => BTreeSet::new(),
        };
    }

    fn show_again(&mut self) {
        let before = std::mem::take(&mut self.shown);
        self.shown = self.worked_out_shown();
        self.keep_place(&before);
    }

    /// The photos to show: those of the collection that match the search
    /// or description, stacks as one, and only the highlights if asked.
    fn worked_out_shown(&mut self) -> Vec<usize> {
        self.liken();
        let mut shown = self.searched();
        if !self.separate_pairs {
            self.catalog.stacks().hide(&mut shown);
        }
        if let Some(all) = &mut self.highlights {
            *all = shown.len();
            shown = self.catalog.highlights(&shown);
        }
        shown
    }

    pub(crate) fn recount(&mut self) {
        self.overview = self.catalog.overview();
    }

    fn click(&mut self, click: Click) {
        if click.range {
            let range = self.range_to(click.at);
            if !click.toggle {
                self.selected.clear();
            }
            self.selected.extend(range);
        } else if click.toggle {
            if !self.selected.remove(&click.at) {
                self.selected.insert(click.at);
            }
            self.anchor = Some(click.at);
        } else {
            self.selected = [click.at].into();
            self.anchor = Some(click.at);
        }
        self.focus = Some(click.at);
        self.sync_drafts();
    }

    fn range_to(&self, at: usize) -> Vec<usize> {
        let position = |index: usize| self.shown.iter().position(|&shown| shown == index);
        let end = position(at).unwrap_or(0);
        let start = self.anchor.and_then(position).unwrap_or(end);
        self.shown.get(start.min(end)..=start.max(end)).unwrap_or_default().to_vec()
    }

    /// The photo `steps` places from `at` in the shown order, stopping at the ends.
    pub fn neighbour(&self, at: usize, steps: isize) -> Option<usize> {
        let position = self.shown.iter().position(|&shown| shown == at)?;
        let last = self.shown.len().checked_sub(1)?;
        let moved = position.saturating_add_signed(steps).min(last);
        self.shown.get(moved).copied()
    }

    /// Fills the caption, note, creator, copyright and place fields from the
    /// photo now in focus.
    pub(crate) fn sync_drafts(&mut self) {
        self.drafts.extend(self.kept_drafts());
    }

    /// What the caption, note, creator, copyright and place fields say of the
    /// photo now in focus before anything is typed.
    pub(crate) fn kept_drafts(&self) -> [(Field, String); 6] {
        let entry = self.current().and_then(|at| self.catalog.get(at));
        let caption = entry.and_then(|e| e.caption()).unwrap_or_default().to_owned();
        let place = entry.and_then(sin_catalog::Entry::place);
        let meta = entry.map(|e| &e.meta);
        let creator = meta.and_then(|m| m.creator.clone()).unwrap_or_default();
        let copyright = meta.and_then(|m| m.copyright.clone()).unwrap_or_default();
        let note = meta.and_then(|m| m.note.clone()).unwrap_or_default();
        let degrees = |of: fn(Place) -> f64| place.map(|p| super::placing::shown(of(p)));
        let (latitude, longitude) = (degrees(Place::latitude), degrees(Place::longitude));
        [
            (Field::Creator, creator),
            (Field::Copyright, copyright),
            (Field::Caption, caption),
            (Field::Note, note),
            (Field::Latitude, latitude.unwrap_or_default()),
            (Field::Longitude, longitude.unwrap_or_default()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::Sort;

    use super::*;
    use crate::app::library::testing::library;

    #[test]
    fn highlights_show_the_best_of_what_is_shown_until_turned_off() {
        let names: Vec<String> = (0..40).map(|n| format!("{n:02}.jpg")).collect();
        let mut library = library(&names.iter().map(String::as_str).collect::<Vec<_>>());
        drop(library.catalog.apply(&[7], &sin_catalog::Edit::Favorite(true)));
        library.selected = (0..40).collect();
        library.browse(Msg::Highlights(true));
        assert_eq!((library.shown.len(), library.highlights), (19, Some(40)));
        assert!(library.shown.contains(&7) && library.selected.len() == 19);
        library.browse(Msg::Show(Collection::Favorites));
        assert_eq!((library.shown.clone(), library.highlights), (vec![7], Some(1)));
        library.browse(Msg::Show(Collection::All));
        library.browse(Msg::Highlights(false));
        assert_eq!(library.shown.len(), 40);
    }

    #[test]
    fn clicks_select_toggle_and_extend() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
        library.sort = Sort { key: SortKey::Name, descending: false };
        library.reselect();
        library.browse(Msg::Click(Click::plain(1)));
        library.browse(Msg::Click(Click { at: 3, toggle: false, range: true }));
        assert_eq!(library.selected, [1, 2, 3].into());
        library.browse(Msg::Click(Click { at: 2, toggle: true, range: false }));
        assert_eq!(library.selected, [1, 3].into());
        library.browse(Msg::Click(Click { at: 0, toggle: true, range: true }));
        assert_eq!(library.selected, [0, 1, 2, 3].into());
        library.browse(Msg::SelectNone);
        assert!(library.selected.is_empty());
        library.browse(Msg::SelectAll);
        assert_eq!(library.selected.len(), 4);
    }

    #[test]
    fn searching_keeps_only_the_selection_still_shown() {
        let mut library = library(&["beach.jpg", "city.jpg"]);
        library.browse(Msg::SelectAll);
        library.browse(Msg::Search("beach".into()));
        assert_eq!(library.shown.len(), 1);
        assert_eq!(library.selected.len(), 1);
        assert_eq!(library.focus, library.shown.first().copied());
    }

    #[test]
    fn order_and_size_follow_the_user() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        let newest_first = library.shown.clone();
        library.browse(Msg::Reverse);
        assert_eq!(library.shown, newest_first.iter().rev().copied().collect::<Vec<_>>());
        library.browse(Msg::SortBy(SortKey::Name));
        assert_eq!(library.sort.key, SortKey::Name);
        library.browse(Msg::ThumbSize(9999.0));
        assert!((library.thumb_size - THUMB_SIZES.1).abs() < f32::EPSILON);
        library.browse(Msg::Show(Collection::Favorites));
        assert!(library.shown.is_empty() && library.focus.is_none());
    }

    #[test]
    fn neighbours_stop_at_the_ends() {
        let library = library(&["a.jpg", "b.jpg", "c.jpg"]);
        let first = library.shown[0];
        let last = library.shown[2];
        assert_eq!(library.neighbour(first, -1), Some(first));
        assert_eq!(library.neighbour(first, 5), Some(last));
        assert_eq!(library.neighbour(99, 1), None);
    }
}
