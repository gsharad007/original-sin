//! Where the photo in the viewer stands among those shown, so that one
//! which leaves them, as when it is no longer a favourite, does not lose
//! the user's place.

use std::collections::HashSet;

use crate::app::library::Library;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It is the one at this place.
    At(usize),
    /// It has left; the one at this place came after it.
    Before(usize),
}

impl Standing {
    /// The place so many steps on, which may be past the ends.
    #[must_use]
    pub const fn step(self, steps: isize) -> Option<usize> {
        match self {
            Self::Before(next) if steps > 0 => next.checked_add_signed(steps - 1),
            Self::At(place) | Self::Before(place) => place.checked_add_signed(steps),
        }
    }
}

impl Library {
    /// Where a photo stands among those shown, if it is one of them or was
    /// as the viewer went to it.
    #[must_use]
    pub fn standing(&self, at: usize) -> Option<Standing> {
        let place = self.shown.iter().position(|&shown| shown == at);
        place.map(Standing::At).or_else(|| self.left(at).map(Standing::Before))
    }

    /// The place among those shown of the photo after this one, if it is in
    /// the viewer and has left them.
    pub(super) fn left(&self, at: usize) -> Option<usize> {
        let viewer = self.viewer.as_ref()?;
        viewer.left.filter(|_| self.shown_for(viewer.at) == self.shown_for(at))
    }

    /// Notes where the photo in the viewer stood among those shown
    /// `before`, if it is no longer one of them.
    pub(in crate::app::library) fn keep_place(&mut self, before: &[usize]) {
        let Some(at) = self.viewer.as_ref().map(|viewer| viewer.at) else { return };
        let here = self.shown_for(at);
        let stood = before.iter().position(|&shown| shown == here).or_else(|| self.left(at));
        let is_shown = self.shown.contains(&here);
        let left = stood.filter(|_| !is_shown).map(|place| self.still_shown(before, place));
        if let Some(viewer) = &mut self.viewer {
            viewer.left = left;
        }
    }

    /// How many of the first so many shown before are shown still.
    fn still_shown(&self, before: &[usize], first: usize) -> usize {
        let shown: HashSet<usize> = self.shown.iter().copied().collect();
        before.iter().take(first).filter(|at| shown.contains(at)).count()
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Collection, Edit};

    use crate::app::library::testing::library;
    use crate::app::library::{Library, browse, edit, viewer::Msg};

    /// Five favourites, with the one at this place in the viewer.
    fn favourites(place: usize) -> (Library, Vec<usize>) {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"]);
        let all = library.shown.clone();
        drop(library.catalog.apply(&all, &Edit::Favorite(true)));
        library.browse(browse::Msg::Show(Collection::Favorites));
        library.view(Msg::Open(all[place]));
        (library, all)
    }

    fn unlike(library: &mut Library) {
        drop(library.edit(edit::Msg::Apply(Edit::Favorite(false))));
    }

    fn at(library: &Library) -> Option<usize> {
        library.viewer.as_ref().map(|viewer| viewer.at)
    }

    #[test]
    fn a_photo_that_leaves_the_view_is_stepped_on_from_where_it_was() {
        for (steps, to) in [(1, 3), (2, 4), (-1, 1), (isize::MIN, 0), (isize::MAX, 4)] {
            let (mut library, all) = favourites(2);
            unlike(&mut library);
            assert_eq!((library.shown.len(), at(&library)), (4, Some(all[2])), "still in view");
            library.view(Msg::Step(steps));
            assert_eq!(at(&library), Some(all[to]), "{steps}");
        }
    }

    #[test]
    fn one_after_another_can_leave() {
        let (mut library, all) = favourites(1);
        for next in [2, 3, 4] {
            unlike(&mut library);
            library.view(Msg::Step(1));
            assert_eq!(at(&library), Some(all[next]));
        }
        unlike(&mut library);
        library.view(Msg::Step(1));
        assert_eq!(at(&library), Some(all[4]), "none after the last");
        library.view(Msg::Step(-1));
        assert_eq!(at(&library), Some(all[0]));
    }

    #[test]
    fn a_photo_that_left_keeps_its_place_as_others_go_and_loses_it_when_back() {
        let (mut library, all) = favourites(3);
        unlike(&mut library);
        drop(library.catalog.apply(&[all[0]], &Edit::Favorite(false)));
        library.reselect();
        library.view(Msg::Step(1));
        assert_eq!(at(&library), Some(all[4]));
        library.view(Msg::Step(-1));
        assert_eq!(at(&library), Some(all[2]));
        unlike(&mut library);
        drop(library.edit(edit::Msg::Apply(Edit::Favorite(true))));
        assert_eq!(library.viewer.as_ref().and_then(|viewer| viewer.left), None);
    }

    #[test]
    fn leaving_the_viewer_comes_back_to_the_photo_that_took_its_place() {
        let (mut library, all) = favourites(2);
        unlike(&mut library);
        library.view(Msg::Close);
        assert_eq!((library.focus, library.selected.clone()), (Some(all[3]), [all[3]].into()));
        let (mut library, all) = favourites(4);
        unlike(&mut library);
        library.view(Msg::Close);
        assert_eq!(library.focus, Some(all[3]), "the one before, where none comes after");
        let (mut library, all) = favourites(4);
        unlike(&mut library);
        library.view(Msg::Slideshow { now: 0.0, interval: 3.0 });
        library.view(Msg::Advance(3.0));
        assert_eq!(at(&library), Some(all[0]), "a slideshow goes round");
    }
}
