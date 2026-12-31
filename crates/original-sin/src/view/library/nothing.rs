//! What the grid says when it has no photos to show, and the ways on.

use eframe::egui;
use sin_catalog::Collection;

use crate::app::library::{Library, Tool, browse, judging, tools};
use crate::app::tasks::Kind;
use crate::app::{Msg, Tab};

/// Why there is nothing here, and the way on.
pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let (why, way, msg) = way_on(library);
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(super::muted(why).size(16.0));
        let on = ui.button(way).clicked().then_some(msg);
        on.into_iter().chain(everywhere(library, ui)).chain(restore(library, ui)).collect()
    })
    .inner
}

/// What is not in one collection may be elsewhere in the library.
fn everywhere(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let part = library.collection != Collection::All && !library.query.trim().is_empty();
    let pressed = part && ui.button("Search all photos").clicked();
    pressed.then(|| browse::Msg::Show(Collection::All).into())
}

/// A library with nothing in it may be one that lost its photos.
fn restore(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    if library.overview.total == 0 { super::restoring(ui) } else { None }
}

fn way_on(library: &Library) -> (String, &'static str, Msg) {
    let query = library.query.trim();
    if library.overview.total == 0 {
        return ("No photos here yet.".to_owned(), "Import photos", Msg::Tab(Tab::Import));
    }
    if query.is_empty() {
        return out_of(library);
    }
    let why = format!("Nothing here matches \u{201c}{query}\u{201d}.");
    (why, "Clear the search", browse::Msg::Search(String::new()).into())
}

/// Why the collection is empty: looking may fill it, or nothing will.
fn out_of(library: &Library) -> (String, &'static str, Msg) {
    let all = browse::Msg::Show(Collection::All).into();
    let (why, look) = not_found(library);
    let (way, msg) = look.map_or(("Show all photos", all), |look| ("Check them now", look));
    (why.to_owned(), way, msg)
}

/// What fills a list once the photos have been looked at: what is said if
/// none are found, what if not all have been looked at, and what looks.
type Search = (&'static str, &'static str, Kind);

const BLURRY: Search =
    ("No photo looks blurry.", "Not all photos have been checked for blur yet.", Kind::Judging);
const SHUT: Search =
    ("No eyes are shut.", "Not all photos have been checked for shut eyes yet.", Kind::Judging);
const ALIKE: Search = (
    "No photos look alike.",
    "No exact copies. Not all photos have been checked for look-alikes yet.",
    Kind::LookAlikes,
);

/// What is said of a list with nothing in it, and the way to look for what
/// would fill it if not all photos have been looked at.
fn not_found(library: &Library) -> (&'static str, Option<Msg>) {
    let search = match library.collection {
        Collection::Blurry => BLURRY,
        Collection::ClosedEyes => SHUT,
        Collection::Duplicates => ALIKE,
        Collection::Bursts => return ("No photos were taken in quick runs.", None),
        _ => return ("Nothing here.", None),
    };
    searched(library, search)
}

fn searched(library: &Library, (none, not_yet, kind): Search) -> (&'static str, Option<Msg>) {
    let judges = kind == Kind::Judging;
    let is_done = if judges { library.is_judged() } else { library.is_compared() };
    if is_done {
        return (none, None);
    }
    if library.tasks.is_running(kind) {
        return ("Nothing so far. The photos are being checked now.", None);
    }
    let alike = tools::Msg::Run(Tool::LookAlikes);
    (not_yet, Some(if judges { judging::Msg::Judge.into() } else { alike.into() }))
}
