//! One photo at a time: zoom, pan, step, slideshow and side-by-side compare.

use super::Library;

mod compare;
mod standing;

pub(crate) const ZOOM_RANGE: (f32, f32) = (0.05, 16.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    Fit,
    Scale(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slideshow {
    pub interval: f64,
    pub next_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Viewer {
    pub at: usize,
    pub zoom: Zoom,
    pub pan: (f32, f32),
    pub slideshow: Option<Slideshow>,
    /// The photos shown beside this one, at most three.
    pub compare: Vec<usize>,
    /// Once it is no longer among the photos shown, how many of them came
    /// before it.
    pub left: Option<usize>,
}

impl Viewer {
    #[must_use]
    pub const fn new(at: usize) -> Self {
        let (zoom, pan) = (Zoom::Fit, (0.0, 0.0));
        Self { at, zoom, pan, slideshow: None, compare: Vec::new(), left: None }
    }

    /// Another photo in place of this one, whole; while comparing, the
    /// same part of it, as that is what is being compared.
    const fn go_to(&mut self, at: usize) {
        (self.at, self.left) = (at, None);
        if self.compare.is_empty() {
            (self.zoom, self.pan) = (Zoom::Fit, (0.0, 0.0));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Open(usize),
    Close,
    Step(isize),
    Zoom(Zoom),
    ZoomBy {
        factor: f32,
        fitted: f32,
    },
    Pan(f32, f32),
    Slideshow {
        now: f64,
        interval: f64,
    },
    Advance(f64),
    Compare,
    /// Show another file of the stack the photo on screen is in: its RAW,
    /// or its Live Photo's video.
    Partner(usize),
}

impl Library {
    pub(super) fn view(&mut self, msg: Msg) {
        match msg {
            Msg::Open(at) => self.open_viewer(at),
            Msg::Close => self.close_viewer(),
            Msg::Step(steps) => self.step_viewer(steps),
            Msg::Advance(now) => self.advance(now),
            Msg::Compare => self.compare(),
            Msg::Partner(partner) => self.show_partner(partner),
            other => {
                if let Some(viewer) = &mut self.viewer {
                    adjust(viewer, other);
                }
            }
        }
    }

    fn open_viewer(&mut self, at: usize) {
        self.retouch.leave_photo();
        self.faces.picked = None;
        self.viewer = Some(Viewer::new(at));
        self.focus = Some(at);
        self.sync_drafts();
    }

    /// Leaves the viewer, and sorting through photos if none were sorted,
    /// else shows what was sorted.
    fn close_viewer(&mut self) {
        self.retouch.leave_photo();
        self.faces.picked = None;
        self.sorting = self.sorting.take().filter(|sorting| sorting.done() > 0);
        let near = self.viewer.as_ref().map(|viewer| self.nearest(self.shown_for(viewer.at)));
        self.viewer = None;
        if let Some(near) = near {
            self.come_back_to(near);
        }
    }

    /// The photo itself, or if it has left those shown, the one now in its
    /// place.
    fn nearest(&self, at: usize) -> usize {
        let beside = |steps| self.following(at, steps).filter(|_| self.left(at).is_some());
        beside(1).or_else(|| beside(-1)).unwrap_or(at)
    }

    /// Goes to a photo in the grid, which is then chosen: with the others
    /// if it was one of several, else alone.
    fn come_back_to(&mut self, at: usize) {
        self.focus = Some(at);
        self.anchor = Some(at);
        if !self.selected.contains(&at) {
            self.selected = [at].into();
        }
    }

    fn show_partner(&mut self, partner: usize) {
        let Some(at) = self.viewer.as_ref().map(|v| v.at) else { return };
        if partner != at && self.catalog.stacks().members(at).contains(&partner) {
            self.retouch.leave_photo();
            self.faces.picked = None;
            self.viewer = Some(Viewer::new(partner));
            self.sync_drafts();
        }
    }

    fn step_viewer(&mut self, steps: isize) {
        let Some(at) = self.viewer.as_ref().map(|v| self.shown_for(v.at)) else { return };
        let first = || self.first_apart().filter(|_| self.left(at).is_none());
        self.jump(self.following(at, steps).or_else(first));
    }

    pub(super) fn jump(&mut self, next: Option<usize>) {
        if let (Some(viewer), Some(next)) = (&mut self.viewer, next) {
            self.retouch.leave_photo();
            self.faces.picked = None;
            viewer.go_to(next);
            self.focus = Some(next);
            self.sync_drafts();
        }
    }

    fn advance(&mut self, now: f64) {
        let Some(viewer) = &mut self.viewer else { return };
        let Some(show) = viewer.slideshow.filter(|show| now >= show.next_at) else { return };
        viewer.slideshow = Some(Slideshow { next_at: now + show.interval, ..show });
        let on_screen = viewer.at;
        let at = self.shown_for(on_screen);
        let next = self.following(at, 1).filter(|&next| next != at);
        self.jump(next.or_else(|| self.first_apart()));
    }
}

fn zoomed(zoom: Zoom, factor: f32, fitted: f32) -> Zoom {
    let now = match zoom {
        Zoom::Fit => fitted,
        Zoom::Scale(scale) => scale,
    };
    Zoom::Scale((now * factor).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1))
}

fn adjust(viewer: &mut Viewer, msg: Msg) {
    match msg {
        Msg::Zoom(zoom) => {
            viewer.zoom = zoom;
            viewer.pan = (0.0, 0.0);
        }
        Msg::ZoomBy { factor, fitted } => viewer.zoom = zoomed(viewer.zoom, factor, fitted),
        Msg::Pan(dx, dy) => viewer.pan = (viewer.pan.0 + dx, viewer.pan.1 + dy),
        Msg::Slideshow { now, interval } => {
            viewer.slideshow = match viewer.slideshow {
                Some(_) => None,
                None => Some(Slideshow { interval, next_at: now + interval }),
            };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::library;

    pub(super) fn viewing(names: &[&str]) -> Library {
        let mut library = library(names);
        let first = library.shown[0];
        library.view(Msg::Open(first));
        library
    }

    #[test]
    fn stepping_moves_through_the_shown_photos_and_closing_selects() {
        let mut library = viewing(&["a.jpg", "b.jpg", "c.jpg"]);
        library.view(Msg::Step(1));
        let second = library.shown[1];
        assert_eq!(library.viewer.as_ref().map(|v| v.at), Some(second));
        library.view(Msg::Close);
        assert!(library.viewer.is_none());
        assert_eq!(library.selected, [second].into());
        library.view(Msg::Step(1));
        assert!(library.viewer.is_none());
    }

    #[test]
    fn closing_keeps_the_others_chosen_with_the_photo_seen_last() {
        let mut library = viewing(&["a.jpg", "b.jpg", "c.jpg"]);
        let shown = library.shown.clone();
        library.selected = [shown[0], shown[1]].into();
        library.view(Msg::Step(1));
        library.view(Msg::Close);
        assert_eq!((library.focus, library.selected.len()), (Some(shown[1]), 2));
        library.view(Msg::Open(shown[2]));
        library.view(Msg::Close);
        assert_eq!(library.selected, [shown[2]].into(), "not one of them, so chosen alone");
    }

    #[test]
    fn zoom_and_pan_stay_in_range() {
        let mut library = viewing(&["a.jpg"]);
        library.view(Msg::ZoomBy { factor: 1000.0, fitted: 0.5 });
        assert_eq!(library.viewer.as_ref().map(|v| v.zoom), Some(Zoom::Scale(ZOOM_RANGE.1)));
        library.view(Msg::ZoomBy { factor: 0.5, fitted: 0.5 });
        library.view(Msg::Pan(3.0, 4.0));
        assert_eq!(library.viewer.as_ref().map(|v| v.pan), Some((3.0, 4.0)));
        library.view(Msg::Zoom(Zoom::Fit));
        let viewer = library.viewer.clone().expect("viewer");
        assert_eq!((viewer.zoom, viewer.pan), (Zoom::Fit, (0.0, 0.0)));
    }

    #[test]
    fn a_slideshow_advances_and_wraps() {
        let mut library = viewing(&["a.jpg", "b.jpg"]);
        library.view(Msg::Slideshow { now: 0.0, interval: 3.0 });
        library.view(Msg::Advance(1.0));
        assert_eq!(library.viewer.as_ref().map(|v| v.at), Some(library.shown[0]));
        library.view(Msg::Advance(3.0));
        assert_eq!(library.viewer.as_ref().map(|v| v.at), Some(library.shown[1]));
        library.view(Msg::Advance(6.0));
        assert_eq!(library.viewer.as_ref().map(|v| v.at), Some(library.shown[0]));
        library.view(Msg::Slideshow { now: 7.0, interval: 3.0 });
        assert!(library.viewer.as_ref().is_some_and(|v| v.slideshow.is_none()));
    }
}
