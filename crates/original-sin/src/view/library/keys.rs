//! The commands that only the grid or the viewer can answer: moving over
//! the photos as they are laid out, and zooming from how a photo fits.

use eframe::egui::Ui;

use super::layout::Layout;
use crate::app::Msg;
use crate::app::library::browse::{self, Click};
use crate::app::library::{Library, viewer};
use crate::view::keys::{self, Taken};

/// Moving around the grid as it is laid out, and choosing the photo in
/// focus or letting it go.
pub(super) fn grid(library: &Library, layout: &Layout, ui: &Ui) -> Vec<Msg> {
    let moves = keys::all_here(ui).into_iter().filter_map(|taken| moved(library, layout, taken));
    let space = library.focus.filter(|_| keys::here(ui, "grid.choose"));
    let chosen = space.map(|at| browse::Msg::Click(Click { at, toggle: true, range: false }));
    moves.chain(chosen).map(Msg::from).collect()
}

/// How many rows Page Up and Page Down move.
const PAGE: isize = 4;

#[derive(Clone, Copy)]
enum Move {
    Along(isize),
    Rows(isize),
}

impl Move {
    fn steps(self, position: usize, layout: &Layout) -> isize {
        match self {
            Self::Along(steps) => steps,
            Self::Rows(rows) => layout.down(position, rows),
        }
    }
}

const MOVES: [(&str, Move); 8] = [
    ("move.left", Move::Along(-1)),
    ("move.right", Move::Along(1)),
    ("move.up", Move::Rows(-1)),
    ("move.down", Move::Rows(1)),
    ("move.page-up", Move::Rows(-PAGE)),
    ("move.page-down", Move::Rows(PAGE)),
    ("move.first", Move::Along(isize::MIN)),
    ("move.last", Move::Along(isize::MAX)),
];

/// The photo moved to: chosen, with Shift the run up to it, and with Ctrl
/// only gone to.
fn moved(library: &Library, layout: &Layout, taken: Taken) -> Option<browse::Msg> {
    let (_, way) = MOVES.into_iter().find(|(id, _)| *id == taken.id)?;
    let focus = library.focus?;
    let position = library.shown.iter().position(|&at| at == focus)?;
    let at = library.neighbour(focus, way.steps(position, layout))?;
    let click = Click { at, toggle: false, range: taken.shift };
    Some(if taken.ctrl { browse::Msg::Focus(at) } else { browse::Msg::Click(click) })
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
