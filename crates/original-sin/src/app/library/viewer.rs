//! One photo at a time: zoom, pan, step, slideshow and side-by-side compare.

use super::Library;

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
}

/// How many photos the viewer shows at once when comparing.
pub(crate) const MOST_COMPARED: usize = 4;

impl Viewer {
    #[must_use]
    pub const fn new(at: usize) -> Self {
        Self { at, zoom: Zoom::Fit, pan: (0.0, 0.0), slideshow: None, compare: Vec::new() }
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
        if self.sorting.as_ref().is_some_and(|sorting| sorting.done() == 0) {
            self.sorting = None;
        }
        if let Some(viewer) = self.viewer.take() {
            let at = self.shown_for(viewer.at);
            self.focus = Some(at);
            self.selected = [at].into();
            self.anchor = Some(at);
        }
    }

    fn show_partner(&mut self, partner: usize) {
        let Some(at) = self.viewer.as_ref().map(|v| v.at) else { return };
        if partner != at && self.catalog.stacks().members(at).contains(&partner) {
            self.retouch.leave_photo();
            self.faces.picked = None;
            if let Some(viewer) = &mut self.viewer {
                *viewer = Viewer::new(partner);
            }
            self.sync_drafts();
        }
    }

    fn step_viewer(&mut self, steps: isize) {
        let Some(at) = self.viewer.as_ref().map(|v| self.shown_for(v.at)) else { return };
        let next = self.neighbour(at, steps).or_else(|| self.shown.first().copied());
        self.jump(next);
    }

    pub(super) fn jump(&mut self, next: Option<usize>) {
        if let (Some(viewer), Some(next)) = (&mut self.viewer, next) {
            self.retouch.leave_photo();
            self.faces.picked = None;
            *viewer = Viewer { at: next, zoom: Zoom::Fit, pan: (0.0, 0.0), ..viewer.clone() };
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
        if self.shown.last() == Some(&at) {
            self.jump(self.shown.first().copied());
        } else {
            self.step_viewer(1);
        }
    }

    /// Puts other photos beside this one: the other chosen photos when two
    /// to four are chosen, else the next one. Pressing again shows one.
    fn compare(&mut self) {
        let Some(at) = self.viewer.as_ref().map(|v| self.shown_for(v.at)) else { return };
        let chosen = self.shown.iter().copied().filter(|&c| c != at && self.selected.contains(&c));
        let chosen: Vec<usize> = chosen.collect();
        let others = if (1..MOST_COMPARED).contains(&chosen.len()) {
            chosen
        } else {
            self.neighbour(at, 1).filter(|&next| next != at).into_iter().collect()
        };
        if let Some(viewer) = &mut self.viewer {
            viewer.compare = if viewer.compare.is_empty() { others } else { Vec::new() };
        }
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

    fn viewing(names: &[&str]) -> Library {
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
