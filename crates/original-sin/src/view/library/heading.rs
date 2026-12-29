//! The row over the photos, the same height and with the same ends in the
//! grid and the viewer: what is shown at the left, how at the right.

use eframe::egui::{self, Align, Button, Layout, RichText, Slider};
use sin_catalog::{Collection, SortKey};

use super::fixed::line;
use super::{asking, chrome, collections, copies, faces, growing, retouch, steady_menu, thrown};
use crate::app::Msg;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::{Library, THUMB_SIZES, browse, judging, looks, sorting, viewer};
use crate::text;
use crate::view::{keys, reach};

/// Room for the name of what is shown.
const TITLE: f32 = 290.0;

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
    let row = |ui: &mut egui::Ui| {
        let mut picked: Vec<Msg> = panels(ui).into_iter().collect();
        if let Some(sorting) = &library.sorting {
            picked.extend(super::sorting::bar(library, sorting, ui));
            return picked;
        }
        picked.extend(back(library, ui));
        line(ui, TITLE, title(library, ui));
        let right = Layout::right_to_left(Align::Center);
        picked.extend(ui.with_layout(right, |ui| tools(library, ui)).inner);
        picked
    };
    ui.horizontal_centered(row).inner
}

/// What is shown: a photo by its place, name and date, or a collection
/// with how many it holds and the month in view.
fn title(library: &Library, ui: &egui::Ui) -> RichText {
    if let Some(view) = &library.viewer {
        return RichText::new(chrome::whereabouts(library, view.at)).strong();
    }
    if let Some(group) = library.faces.chosen_group() {
        return RichText::new(faces::how_many(group.faces.len())).strong();
    }
    if let Some(answer) = library.asked.as_ref().and_then(|asked| asked.answer.as_ref()) {
        return RichText::new(answered(library, answer)).strong();
    }
    let month = super::grid::month_in_view(ui).map(|month| format!(" \u{b7} {month}"));
    let what = format!("{} \u{b7} {}", collections::title(library), summary(library));
    RichText::new(format!("{what}{}", month.unwrap_or_default())).strong()
}

/// The answer to a question, after where it was looked for if that is not
/// the whole library.
fn answered(library: &Library, answer: &str) -> String {
    if library.collection == Collection::All {
        return answer.to_owned();
    }
    format!("{} \u{b7} {answer}", collections::title(library))
}

/// From the right end: the panels, how things are shown, and last what
/// this collection or photo alone offers, which moves nothing by coming.
fn tools(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = side_panel(library, ui);
    ui.separator();
    if let Some(view) = &library.viewer {
        picked.extend(chrome::looking(library, view, ui));
        reach::late(ui, ui.available_rect_before_wrap());
        picked.extend(chrome::stack(library, view.at, ui));
        return picked;
    }
    picked.extend(steady_menu(ui, "View", |ui| view(library, ui)).unwrap_or_default());
    picked.extend(sort_through(library, ui));
    picked.extend(highlights(library, ui));
    reach::late(ui, ui.available_rect_before_wrap());
    let rest = Layout::left_to_right(Align::Center);
    picked.extend(ui.with_layout(rest, |ui| offered(library, ui)).inner);
    picked
}

/// Hides the collections, or brings them back.
fn panels(ui: &mut egui::Ui) -> Option<Msg> {
    let hint = keys::with_key(ui, "Show or hide the collections", "panel.list");
    let button = ui.button("\u{2630}").on_hover_text(hint);
    button.clicked().then(|| looks::Msg::Collections.into())
}

/// Back from a photo to the grid.
fn back(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let back = ui.add_enabled(library.viewer.is_some(), Button::new("\u{2b05} Back"));
    let hint = keys::with_key(ui, "To the grid", "photo.close");
    back.on_hover_text(hint).clicked().then(|| viewer::Msg::Close.into())
}

/// What the panel at the right holds: editing the photo, or reading about
/// it.
fn side_panel(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let editing = library.retouch.open && library.viewer.is_some();
    let edit = Button::selectable(editing, "Edit");
    let edit = ui.add_enabled(library.current().is_some(), edit);
    let edit = edit.on_hover_text(keys::key_of(ui, "edit.panel")).clicked();
    let reading = library.looks.info && !editing;
    let info = ui.selectable_label(reading, "Info");
    let info = info.on_hover_text(keys::key_of(ui, "panel.info")).clicked();
    let turned = info && (!editing || !library.looks.info);
    let mut picked: Vec<Msg> = turned.then(|| looks::Msg::Info.into()).into_iter().collect();
    match library.focus.filter(|_| library.viewer.is_none()) {
        Some(at) if edit => picked.extend(retouch::open_editor(at)),
        _ => picked.extend((edit || (info && editing)).then(|| Retouch::Panel(!editing).into())),
    }
    picked
}

/// What this collection alone offers.
fn offered(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = asking::read_as(library, ui);
    picked.extend(copies::offered(library, ui));
    picked.extend(thrown::offered(library, ui));
    picked.extend(growing::button(library, ui));
    picked.extend(keep_best(library, ui));
    picked.extend(faces::naming(library, ui));
    picked
}

/// How the grid is ordered and how it looks.
fn view(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = order(library, ui);
    ui.separator();
    picked.extend(size(library, ui));
    picked.extend(showing(library, ui));
    picked.extend(stacking(library, ui));
    picked
}

fn showing(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let whole = switch(ui, library.looks.whole, ("Whole photos", WHOLE));
    let advance =
        switch(ui, library.looks.after == looks::After::Next, ("Go on after marking", ADVANCE));
    let turned = [(whole, looks::Msg::Whole), (advance, looks::Msg::Advance)];
    turned.into_iter().find(|(turned, _)| *turned).map(|(_, msg)| msg.into())
}

fn order(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let keys = SortKey::ALL.into_iter();
    let clicked = keys.filter(|&key| ui.radio(library.sort.key == key, sort_name(key)).clicked());
    let mut picked: Vec<Msg> = clicked.map(|key| browse::Msg::SortBy(key).into()).collect();
    let turned = switch(ui, library.sort.descending, ("Newest or highest first", TURNED));
    picked.extend(turned.then(|| browse::Msg::Reverse.into()));
    picked
}

/// A box ticked while `on`; whether it was clicked.
fn switch(ui: &mut egui::Ui, on: bool, (label, hover): (&str, &str)) -> bool {
    let mut on = on;
    ui.checkbox(&mut on, label).on_hover_text(hover).changed()
}

const TURNED: &str = "Or else oldest or lowest first.";
const ADVANCE: &str = "Goes on to the next photo once a key gives one its stars, flag or label.";
const WHOLE: &str = "Shows each photo whole rather than filling its square.";

fn size(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let mut size = library.thumb_size;
    let slider = Slider::new(&mut size, THUMB_SIZES.0..=THUMB_SIZES.1).show_value(false);
    ui.label("Thumbnail size");
    let changed = ui.add(slider).on_hover_text("Or Ctrl and scroll over the photos").changed();
    changed.then(|| browse::Msg::ThumbSize(size).into())
}

/// Whether a RAW, or a Live Photo's video, is kept under the photo that
/// stands for it, or shown on its own.
fn stacking(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let hover = "Shows a RAW+JPEG pair, or a Live Photo and its video, as one photo. \
                    Stars, tags and moves then apply to the whole stack.";
    let some = !library.catalog.stacks().is_empty();
    let on = !library.separate_pairs;
    let clicked = ui.add_enabled_ui(some, |ui| switch(ui, on, ("Stack pairs", hover))).inner;
    clicked.then(|| browse::Msg::SeparatePairs(!library.separate_pairs).into())
}

/// While bursts are shown: rejecting all but the best of each.
fn keep_best(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    if library.collection != Collection::Bursts || library.shown.is_empty() {
        return None;
    }
    let hover = "Rejects every photo shown of each burst but the one marked Best: eyes open, \
                    then sharpest. Photos you picked or rejected are left as they are, and so \
                    are bursts not judged yet.";
    let button = ui.small_button("Keep the best of each burst").on_hover_text(hover);
    button.clicked().then(|| judging::Msg::KeepBest.into())
}

/// Shows only the best and most varied photos of what is shown, or all.
fn highlights(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let on = library.highlights.is_some();
    let hover = "Shows only the best and most varied photos: those you love, then the \
                    best of each stretch of time, one of each burst or set of look-alikes, \
                    and no rejected, blurry or shut-eyed photos, screenshots or documents.";
    let label = "\u{2728} Highlights";
    let clicked = ui.selectable_label(on, label).on_hover_text(hover).clicked();
    clicked.then(|| browse::Msg::Highlights(!on).into())
}

/// Goes through the chosen photos, or all shown, one at a time.
fn sort_through(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let (label, hover) = super::sorting::START;
    let button = ui.add_enabled(!library.shown.is_empty(), Button::new(label));
    button.on_hover_text(hover).clicked().then(|| sorting::Msg::Start.into())
}

/// How many photos are shown, and of how many when only highlights are.
fn summary(library: &Library) -> String {
    let shown = library.shown.len();
    let Some(all) = library.highlights else { return text::photos(shown) };
    let noun = if shown == 1 { "highlight" } else { "highlights" };
    format!("{} {noun} of {}", text::count(shown), text::photos(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_counts_what_is_shown() {
        let mut library = Library { shown: (0..20_000).collect(), ..Library::default() };
        assert_eq!(summary(&library), "20,000 photos");
        library.shown = vec![7];
        assert_eq!(summary(&library), "1 photo");
        library.highlights = Some(2_400);
        assert_eq!(summary(&library), "1 highlight of 2,400 photos");
    }

    #[test]
    fn every_order_has_its_own_name() {
        let names: std::collections::BTreeSet<_> =
            SortKey::ALL.into_iter().map(sort_name).collect();
        assert_eq!(names.len(), SortKey::ALL.len());
    }
}
