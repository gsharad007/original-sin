//! The commands that only the grid or the viewer can answer: moving over
//! the photos as they are laid out, and zooming from how a photo fits.

use eframe::egui::{Rangef, Ui};

use super::layout::Layout;
use crate::app::Msg;
use crate::app::library::browse::{self, Click};
use crate::app::library::{Library, viewer};
use crate::view::keys::{self, Taken};

/// The grid as it is laid out, and the part of it in view.
#[derive(Clone, Copy)]
pub(super) struct Laid<'a> {
    pub library: &'a Library,
    pub layout: &'a Layout,
    pub view: Rangef,
}

/// Moving around the grid, and choosing the photo in focus or letting it
/// go, each from where the one before went.
pub(super) fn grid(laid: Laid<'_>, ui: &Ui) -> Vec<Msg> {
    let mut focus = laid.library.focus;
    let mut answered = |taken| {
        let (at, msg) = laid.answer(focus?, taken)?;
        focus = Some(at);
        Some(msg.into())
    };
    let asked = if ui.is_enabled() { keys::all_here(ui) } else { Vec::new() };
    asked.into_iter().filter_map(&mut answered).collect()
}

#[derive(Clone, Copy)]
enum Move {
    Along(isize),
    Rows(isize),
    Pages(isize),
}

const MOVES: [(&str, Move); 8] = [
    ("move.left", Move::Along(-1)),
    ("move.right", Move::Along(1)),
    ("move.up", Move::Rows(-1)),
    ("move.down", Move::Rows(1)),
    ("move.page-up", Move::Pages(-1)),
    ("move.page-down", Move::Pages(1)),
    ("move.first", Move::Along(isize::MIN)),
    ("move.last", Move::Along(isize::MAX)),
];

impl Laid<'_> {
    /// What a command says from the photo in focus, and which is after it.
    fn answer(self, focus: usize, taken: Taken) -> Option<(usize, browse::Msg)> {
        if taken.id == "grid.choose" {
            return Some((
                focus,
                browse::Msg::Click(Click { at: focus, toggle: true, range: false }),
            ));
        }
        let (_, way) = MOVES.into_iter().find(|(id, _)| *id == taken.id)?;
        let at = self.library.neighbour(focus, self.steps(focus, way)?)?;
        Some((at, gone(at, taken)))
    }

    fn steps(self, focus: usize, way: Move) -> Option<isize> {
        let rows = match way {
            Move::Along(steps) => return Some(steps),
            Move::Rows(rows) => rows,
            Move::Pages(pages) => pages * self.layout.page(self.view),
        };
        let position = self.library.shown.iter().position(|&at| at == focus)?;
        Some(self.layout.down(position, rows))
    }
}

/// Going to a photo: chosen alone; with Shift, the run up to it, with Ctrl
/// too beside those already chosen; and with Ctrl only gone to.
const fn gone(at: usize, taken: Taken) -> browse::Msg {
    if taken.ctrl && !taken.shift {
        return browse::Msg::Focus(at);
    }
    browse::Msg::Click(Click { at, toggle: taken.ctrl, range: taken.shift })
}

/// Zooming from how the photo fits, and the slideshow from now on.
pub(super) fn viewer(fitted: f32, ui: &Ui) -> Vec<Msg> {
    let now = ui.input(|input| input.time);
    let answers = [
        ("zoom.nearer", viewer::Msg::ZoomBy { factor: 1.25, fitted }),
        ("zoom.further", viewer::Msg::ZoomBy { factor: 0.8, fitted }),
        ("photo.slideshow", viewer::Msg::Slideshow { now, interval: 4.0 }),
    ];
    keys::answered(ui, answers)
}
