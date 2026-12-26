//! Which commands apply to what is on screen, the nearest first.

use eframe::egui::{Context, Popup};

use crate::app::library::{Library, Viewer};
use crate::app::{App, Tab};
use crate::model::Screen;
use crate::view::commands::Place;
use crate::view::reach;

pub(super) fn places(app: &App, ctx: &Context) -> Vec<Place> {
    // WHY: the page of keys goes away by the key that brought it
    if app.keys && app.changing.is_none() {
        return vec![Place::Window];
    }
    if is_covered(app, ctx) {
        return Vec::new();
    }
    let near = if reach::typing(ctx) { Vec::new() } else { beneath(app) };
    near.into_iter().chain([Place::Window, Place::Everywhere]).collect()
}

/// Whether a menu or a dialog lies over the page. Menus are asked after as
/// they were left in the last frame, as none is drawn yet in this one.
fn is_covered(app: &App, ctx: &Context) -> bool {
    let over = ctx.memory(|memory| memory.top_modal_layer().is_some());
    over || Popup::is_any_open(ctx) || in_dialog(&app.library) || app.palette.is_some()
}

/// Whether a dialog of the library is open, or asks what to do with what
/// was sorted.
fn in_dialog(library: &Library) -> bool {
    let sorted = library.sorting.is_some() && library.viewer.is_none();
    let making = [library.printing.open, library.collaging.open, library.slideshowing.open];
    sorted || making.contains(&true) || asks_of_something(library)
}

/// Whether a dialog asks about a photo, an album or a person.
const fn asks_of_something(library: &Library) -> bool {
    let named = library.naming.is_some() || library.relating.is_some();
    let typing = library.codes.typing.is_some() || library.picking.is_some();
    let about = library.growing.person.is_some() || library.sharing.album.is_some();
    library.organising.asking() || library.remaking.is_some() || named || typing || about
}

/// The places of the page on show, whatever lies over it.
pub(in crate::view) fn beneath(app: &App) -> Vec<Place> {
    match app.tab {
        Tab::Map => vec![Place::Map],
        Tab::Import if matches!(app.merge.screen, Screen::Findings(_)) => vec![Place::Review],
        Tab::Library if app.library.is_open() => of_library(&app.library),
        _ => Vec::new(),
    }
}

fn of_library(library: &Library) -> Vec<Place> {
    let Some(view) = &library.viewer else {
        return vec![Place::Moves, Place::Grid, Place::Marks, Place::Photos];
    };
    if library.sorting.is_some() {
        return vec![Place::Sorting, Place::Marks, Place::Zoom];
    }
    viewing(library, view)
}

fn viewing(library: &Library, view: &Viewer) -> Vec<Place> {
    let editing = library.retouch.open || library.retouch.brush.is_some();
    let near = [(is_video(library, view), Place::Video), (editing, Place::Hand)];
    let near = near.into_iter().filter(|(there, _)| *there).map(|(_, place)| place);
    near.chain([Place::Viewer, Place::Zoom, Place::Marks, Place::Photos]).collect()
}

fn is_video(library: &Library, view: &Viewer) -> bool {
    library.catalog.get(view.at).is_some_and(sin_catalog::Entry::is_video)
}

#[cfg(test)]
mod tests;
