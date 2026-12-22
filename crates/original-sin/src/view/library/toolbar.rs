//! Search and the Tools menu, which sit in the window's top bar.

use eframe::egui::{self, Button, Id, Key, Modifiers, TextEdit};

use super::fixed::cross;
use super::{close_once_done, field, menu, steady_menu};
use crate::app::Msg;
use crate::app::library::{Field, Library, browse, describe, edit};

pub(crate) const SEARCH_HINT: &str =
    "Search words, #tag, @person, year:2023, place:Paris, is:fav, rating>=4";
pub(crate) const DESCRIBE_HINT: &str = "Describe a photo: kids on a beach at sunset";

/// Search, then what is done with it, undoing and the tools, all always
/// there and dim while they have nothing to do.
pub(crate) fn bar(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.menu_button("Tools", |ui| picked.extend(menu::tools(library, ui)));
    picked.extend(history(library, ui));
    picked.extend(searched(library, ui));
    picked.extend(describe(library, ui));
    picked.extend(search(library, ui));
    picked
}

fn history(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let buttons = [
        ("Redo", "Ctrl+Shift+Z", library.history.can_redo(), edit::Msg::Redo),
        ("Undo", "Ctrl+Z", library.history.can_undo(), edit::Msg::Undo),
    ];
    let clicked = buttons.into_iter().filter(|(label, keys, usable, _)| {
        ui.add_enabled(*usable, Button::new(*label)).on_hover_text(*keys).clicked()
    });
    clicked.map(|(.., msg)| msg.into()).collect()
}

/// Saving the search by name, and clearing it.
fn searched(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let some = !library.query.trim().is_empty();
    ui.add_enabled_ui(some, |ui| {
        let saved = steady_menu(ui, "Save search", |ui| save_search(library, ui));
        let clear = cross(ui, true, "Clear search");
        let clear = clear.then(|| browse::Msg::Search(String::new()).into());
        clear.into_iter().chain(saved.unwrap_or_default()).collect()
    })
    .inner
}

fn save_search(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Name for this search");
    let mut picked = field(library, ui, Field::SearchName, "Best of 2024");
    let save = ui.button("Save").clicked();
    picked.extend(save.then(|| edit::Msg::Commit(Field::SearchName).into()));
    close_once_done(&picked, ui);
    picked
}

/// The search box, which Ctrl+F and a slash go to from anywhere.
fn search(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let id = Id::unique("search");
    let mut query = library.query.clone();
    let hint = if library.by_description { DESCRIBE_HINT } else { SEARCH_HINT };
    let width = ui.available_width().max(120.0);
    let wanted = wants_search(ui);
    let field = TextEdit::singleline(&mut query).id(id).hint_text(hint).desired_width(width);
    let typed = ui.add(field);
    if wanted {
        typed.request_focus();
    }
    typed.changed().then(|| browse::Msg::Search(query).into())
}

fn wants_search(ui: &egui::Ui) -> bool {
    if !ui.is_enabled() {
        return false;
    }
    let free = !ui.ctx().egui_wants_keyboard_input();
    ui.input_mut(|input| {
        input.consume_key(Modifiers::COMMAND, Key::F)
            || (free && input.consume_key(Modifiers::NONE, Key::Slash))
    })
}

/// Reading the search's words as a description of what photos show.
fn describe(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let on = library.by_description;
    let hover = "Find photos by what they show, in your own words: the photos most \
                    like the description come first. Filters such as year:2023 still apply.";
    let clicked = ui.selectable_label(on, "\u{2728} Describe").on_hover_text(hover).clicked();
    clicked.then(|| describe::Msg::Switch(!on).into())
}
