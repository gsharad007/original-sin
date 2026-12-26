//! What the grid says when it has no photos to show, and the ways on.

use eframe::egui;
use sin_catalog::Collection;

use crate::app::library::{Library, browse};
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
        let all = browse::Msg::Show(Collection::All).into();
        return ("Nothing here.".to_owned(), "Show all photos", all);
    }
    let why = format!("Nothing here matches \u{201c}{query}\u{201d}.");
    (why, "Clear the search", browse::Msg::Search(String::new()).into())
}
