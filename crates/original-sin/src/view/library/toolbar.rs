//! Search, order, thumbnail size and the Tools menu above the grid.

use eframe::egui::{self, ComboBox, Slider, TextEdit};
use sin_catalog::SortKey;

use super::{field, menu, muted};
use crate::app::Msg;
use crate::app::library::{Field, Library, THUMB_SIZES, browse, edit};

pub(crate) const SEARCH_HINT: &str =
    "Search: words, #tag, @person, rating>=4, is:fav, year:2023, place:Paris";

const fn sort_name(key: SortKey) -> &'static str {
    match key {
        SortKey::Date => "Date taken",
        SortKey::Name => "Name",
        SortKey::Rating => "Rating",
        SortKey::Size => "File size",
        SortKey::Folder => "Folder",
    }
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    // Tools first and wrapping rather than clipping, so nothing ends up
    // hidden under the info panel in a narrow window.
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Tools", |ui| picked.extend(menu::tools(library, ui)));
        picked.extend(history(library, ui));
        picked.extend(search(library, ui));
        picked.extend(order(library, ui));
        picked.extend(size(library, ui));
    });
    let chosen = library.selected.len();
    let summary = format!("{} shown · {chosen} chosen", library.shown.len());
    ui.label(muted(summary));
    picked
}

fn history(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let buttons = [
        ("Undo", "Ctrl+Z", library.history.can_undo(), edit::Msg::Undo),
        ("Redo", "Ctrl+Shift+Z", library.history.can_redo(), edit::Msg::Redo),
    ];
    let clicked = buttons.into_iter().filter(|(label, hint, enabled, _)| {
        ui.add_enabled(*enabled, egui::Button::new(*label)).on_hover_text(*hint).clicked()
    });
    clicked.map(|(_, _, _, msg)| msg.into()).collect()
}

fn size(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let mut size = library.thumb_size;
    let slider = Slider::new(&mut size, THUMB_SIZES.0..=THUMB_SIZES.1).show_value(false);
    let changed = ui.add(slider.text("Size")).changed();
    changed.then(|| browse::Msg::ThumbSize(size).into())
}

fn search(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut query = library.query.clone();
    // Leave room for the controls after it: about 440 points.
    let width = (ui.available_width() - 440.0).clamp(120.0, 520.0);
    let typed =
        ui.add(TextEdit::singleline(&mut query).hint_text(SEARCH_HINT).desired_width(width));
    let mut picked: Vec<Msg> =
        typed.changed().then(|| browse::Msg::Search(query).into()).into_iter().collect();
    ui.menu_button("Save search", |ui| {
        ui.label("Name for this search");
        picked.extend(field(library, ui, Field::SearchName, "Best of 2024"));
        picked.extend(
            ui.button("Save").clicked().then(|| edit::Msg::Commit(Field::SearchName).into()),
        );
    });
    picked
}

fn order(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ComboBox::new("sort", "Order").selected_text(sort_name(library.sort.key)).show_ui(ui, |ui| {
        for key in SortKey::ALL {
            let chosen = ui.selectable_label(library.sort.key == key, sort_name(key)).clicked();
            picked.extend(chosen.then(|| browse::Msg::SortBy(key).into()));
        }
    });
    let arrow = if library.sort.descending { "⬇" } else { "⬆" };
    picked.extend(
        ui.button(arrow)
            .on_hover_text("Reverse the order")
            .clicked()
            .then(|| browse::Msg::Reverse.into()),
    );
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_order_has_its_own_name() {
        let names: std::collections::BTreeSet<_> =
            SortKey::ALL.into_iter().map(sort_name).collect();
        assert_eq!(names.len(), SortKey::ALL.len());
    }
}
