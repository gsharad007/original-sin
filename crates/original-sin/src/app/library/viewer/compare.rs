//! Photos beside the one in view. Stepping changes that one and leaves
//! those beside it, zoomed and panned alike.

use super::standing::Standing;
use crate::app::library::Library;

/// How many photos the viewer shows at once when comparing.
const MOST_COMPARED: usize = 4;

impl Library {
    /// Puts other photos beside this one: the other chosen photos when two
    /// to four are chosen, else the next one. Pressing again shows one.
    pub(super) fn compare(&mut self) {
        let Some(at) = self.viewer.as_ref().map(|v| self.shown_for(v.at)) else { return };
        let others = self.others(at);
        if let Some(viewer) = &mut self.viewer {
            viewer.compare = if viewer.compare.is_empty() { others } else { Vec::new() };
        }
    }

    fn others(&self, at: usize) -> Vec<usize> {
        let chosen = self.shown.iter().copied().filter(|&c| c != at && self.selected.contains(&c));
        let chosen: Vec<usize> = chosen.collect();
        if (1..MOST_COMPARED).contains(&chosen.len()) {
            return chosen;
        }
        self.following(at, 1).filter(|&next| next != at).into_iter().collect()
    }

    /// The photos beside the one in view.
    fn compared(&self) -> &[usize] {
        self.viewer.as_ref().map_or(&[], |viewer| &viewer.compare)
    }

    /// The photo `steps` on from `at`, over those it is compared with, so
    /// that none is shown twice.
    pub fn following(&self, at: usize, steps: isize) -> Option<usize> {
        let standing = self.standing(at)?;
        let before = self.shown.get(..standing.step(0)?)?;
        let after = self.shown.get(standing.step(1)?..)?;
        let next = self.passing((before, after), steps);
        next.or_else(|| matches!(standing, Standing::At(_)).then_some(at))
    }

    /// The photo so many steps along those before or after one, over those
    /// it is compared with, stopping at the ends.
    fn passing(&self, (before, after): (&[usize], &[usize]), steps: isize) -> Option<usize> {
        let apart = |other: &usize| !self.compared().contains(other);
        let most = steps.unsigned_abs();
        if steps.is_positive() {
            after.iter().copied().filter(apart).take(most).last()
        } else {
            before.iter().rev().copied().filter(apart).take(most).last()
        }
    }

    /// The first photo shown that is not beside the one in view.
    pub(super) fn first_apart(&self) -> Option<usize> {
        self.shown.iter().copied().find(|at| !self.compared().contains(at))
    }
}

#[cfg(test)]
mod tests {
    use crate::app::library::testing::library;
    use crate::app::library::viewer::tests::viewing;
    use crate::app::library::{Library, Zoom, viewer::Msg};

    #[test]
    fn stepping_while_comparing_goes_over_the_photos_beside_and_keeps_the_zoom() {
        let mut library = viewing(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
        let shown = library.shown.clone();
        let seen = |library: &Library| library.viewer.clone().map(|v| (v.at, v.compare));
        library.view(Msg::Compare);
        library.view(Msg::ZoomBy { factor: 2.0, fitted: 1.0 });
        library.view(Msg::Pan(3.0, 4.0));
        for at in [shown[2], shown[3], shown[3]] {
            library.view(Msg::Step(1));
            assert_eq!(seen(&library), Some((at, vec![shown[1]])));
        }
        let viewer = library.viewer.clone().expect("viewer");
        assert_eq!((viewer.zoom, viewer.pan), (Zoom::Scale(2.0), (3.0, 4.0)));
        library.view(Msg::Step(isize::MIN));
        assert_eq!(library.current(), Some(shown[0]));
        library.view(Msg::Compare);
        library.view(Msg::Step(1));
        assert_eq!(library.viewer.as_ref().map(|v| v.zoom), Some(Zoom::Fit));
    }

    #[test]
    fn a_slideshow_beside_the_last_photo_wraps_before_it() {
        let mut library = viewing(&["a.jpg", "b.jpg", "c.jpg"]);
        let shown = library.shown.clone();
        library.view(Msg::Step(1));
        library.view(Msg::Compare);
        library.view(Msg::Slideshow { now: 0.0, interval: 3.0 });
        library.view(Msg::Advance(3.0));
        assert_eq!(library.current(), Some(shown[0]));
    }

    #[test]
    fn compare_puts_the_other_chosen_photos_beside() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"]);
        let compared = |library: &Library| library.viewer.as_ref().map(|v| v.compare.clone());
        let shown = library.shown.clone();
        library.selected = [shown[0], shown[2], shown[3], shown[4]].into();
        library.view(Msg::Open(shown[0]));
        library.view(Msg::Compare);
        assert_eq!(compared(&library), Some(vec![shown[2], shown[3], shown[4]]));
        library.view(Msg::Compare);
        assert_eq!(compared(&library), Some(vec![]));
        library.selected = shown.iter().copied().collect();
        library.view(Msg::Compare);
        assert_eq!(compared(&library), Some(vec![shown[1]]));
    }
}
