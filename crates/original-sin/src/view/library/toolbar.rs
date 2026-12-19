//! Search, order, thumbnail size and the Tools menu above the grid.

use eframe::egui::{self, Align, ComboBox, Layout, Slider, TextEdit};
use sin_catalog::SortKey;

use super::{field, menu, muted};
use crate::app::Msg;
use crate::app::library::{Field, Library, THUMB_SIZES, browse, describe, edit, judging, sorting};

pub(crate) const SEARCH_HINT: &str =
    "Search: words, #tag, @person, rating>=4, is:fav, year:2023, place:Paris";
pub(crate) const DESCRIBE_HINT: &str = "Describe a photo: kids on a beach at sunset";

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
    // WHY: laid out from the right edge so the search box takes what is left
    ui.horizontal(|ui| {
        ui.menu_button("Tools", |ui| picked.extend(menu::tools(library, ui)));
        picked.extend(history(library, ui));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            picked.extend(size(library, ui));
            picked.extend(order(library, ui));
            picked.extend(save_search(library, ui));
            picked.extend(describe(library, ui));
            picked.extend(search(library, ui));
        });
    });
    ui.horizontal(|ui| picked.extend(second_row(library, ui)));
    picked
}

/// Highlights, sorting through and watching someone grow, then how many
/// photos are shown, and what bursts and pairs offer.
fn second_row(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked: Vec<Msg> = highlights(library, ui).into_iter().collect();
    picked.extend(sort_through(library, ui));
    picked.extend(super::growing::button(library, ui));
    ui.label(muted(summary(library)));
    picked.extend(keep_best(library, ui));
    picked.extend(stacking(library, ui));
    picked
}

/// When some photos have partners: a RAW, or a Live Photo's video, kept
/// under the photo that stands for them, or shown on their own.
fn stacking(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    if library.catalog.stacks().is_empty() {
        return None;
    }
    let on = !library.separate_pairs;
    let hover = "Shows a RAW+JPEG pair, or a Live Photo and its video, as one photo. \
                    Stars, tags and moves then apply to the whole stack.";
    let clicked = ui.selectable_label(on, "Stack pairs").on_hover_text(hover).clicked();
    clicked.then(|| browse::Msg::SeparatePairs(on).into())
}

/// While bursts are shown: rejecting all but the best of each.
fn keep_best(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    if library.collection != sin_catalog::Collection::Bursts || library.shown.is_empty() {
        return None;
    }
    let hover = "Rejects every photo of each burst but the one marked Best: eyes open, \
                    then sharpest. Photos you picked or rejected are left as they are.";
    let button = ui.small_button("Keep the best of each burst").on_hover_text(hover);
    button.clicked().then(|| judging::Msg::KeepBest.into())
}

/// Shows only the best and most varied photos of what is shown, or all.
fn highlights(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let on = library.highlights.is_some();
    let hover = "Shows only the best and most varied photos: those you love, then the \
                    best of each stretch of time, one of each burst or set of look-alikes, \
                    and no rejected, blurry or shut-eyed photos, screenshots or documents.";
    let clicked = ui.selectable_label(on, "\u{2728} Highlights").on_hover_text(hover).clicked();
    clicked.then(|| browse::Msg::Highlights(!on).into())
}

/// Goes through the chosen photos, or all shown, one at a time.
fn sort_through(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let (label, hover) = super::sorting::START;
    let button = ui.add_enabled(!library.shown.is_empty(), egui::Button::new(label));
    button.on_hover_text(hover).clicked().then(|| sorting::Msg::Start.into())
}

/// How many photos are shown, of how many when only highlights are, and
/// how many of them are chosen, if any.
fn summary(library: &Library) -> String {
    let (shown, chosen) = (library.shown.len(), library.selected.len());
    let highlights = |all: usize| {
        let noun = if shown == 1 { "highlight" } else { "highlights" };
        format!("{} {noun} of {}", crate::text::count(shown), crate::text::photos(all))
    };
    let photos = library.highlights.map_or_else(|| crate::text::photos(shown), highlights);
    if chosen == 0 {
        photos
    } else {
        format!("{photos} \u{b7} {} chosen", crate::text::count(chosen))
    }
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
    ui.spacing_mut().slider_width = 90.0;
    let changed = ui.add(slider).on_hover_text("Thumbnail size").changed();
    changed.then(|| browse::Msg::ThumbSize(size).into())
}

fn search(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let mut query = library.query.clone();
    let width = ui.available_width().clamp(120.0, 640.0);
    let hint = if library.by_description { DESCRIBE_HINT } else { SEARCH_HINT };
    let typed = ui.add(TextEdit::singleline(&mut query).hint_text(hint).desired_width(width));
    typed.changed().then(|| browse::Msg::Search(query).into())
}

/// Reading the search's words as a description of what photos show.
fn describe(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let on = library.by_description;
    let hover = "Find photos by what they show, in your own words: the photos most \
                    like the description come first. Filters such as year:2023 still apply.";
    let clicked = ui.selectable_label(on, "\u{2728} Describe").on_hover_text(hover).clicked();
    clicked.then(|| describe::Msg::Switch(!on).into())
}

fn save_search(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.menu_button("Save search", |ui| {
        ui.label("Name for this search");
        picked.extend(field(library, ui, Field::SearchName, "Best of 2024"));
        picked.extend(
            ui.button("Save").clicked().then(|| edit::Msg::Commit(Field::SearchName).into()),
        );
    });
    picked
}

/// The order and the button that reverses it, added right to left.
fn order(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let arrow = if library.sort.descending { "\u{2b07}" } else { "\u{2b06}" };
    let reverse = ui.button(arrow).on_hover_text("Reverse the order").clicked();
    let mut picked: Vec<Msg> = reverse.then(|| browse::Msg::Reverse.into()).into_iter().collect();
    let sort = ComboBox::from_id_salt("sort").selected_text(sort_name(library.sort.key));
    let shown = sort.show_ui(ui, |ui| {
        for key in SortKey::ALL {
            let chosen = ui.selectable_label(library.sort.key == key, sort_name(key)).clicked();
            picked.extend(chosen.then(|| browse::Msg::SortBy(key).into()));
        }
    });
    shown.response.on_hover_text("Order");
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_mentions_chosen_photos_only_when_there_are_some() {
        let mut library = Library { shown: (0..20_000).collect(), ..Library::default() };
        assert_eq!(summary(&library), "20,000 photos");
        library.shown = vec![7];
        library.selected = [7].into();
        assert_eq!(summary(&library), "1 photo \u{b7} 1 chosen");
        library.highlights = Some(2_400);
        assert_eq!(summary(&library), "1 highlight of 2,400 photos \u{b7} 1 chosen");
    }

    #[test]
    fn every_order_has_its_own_name() {
        let names: std::collections::BTreeSet<_> =
            SortKey::ALL.into_iter().map(sort_name).collect();
        assert_eq!(names.len(), SortKey::ALL.len());
    }
}
