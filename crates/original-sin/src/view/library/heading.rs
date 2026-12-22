//! The row over the grid, which says what is shown and how.

use eframe::egui::{self, RichText, Slider};
use sin_catalog::{Collection, SortKey};

use super::{collections, muted, steady_menu};
use crate::app::Msg;
use crate::app::library::{Library, THUMB_SIZES, browse, judging, looks, sorting};
use crate::text;

/// Narrower than this, the buttons are signs without words.
const WORDY: f32 = 560.0;

const fn sort_name(key: SortKey) -> &'static str {
    match key {
        SortKey::Date => "Date taken",
        SortKey::Name => "Name",
        SortKey::Rating => "Rating",
        SortKey::Size => "File size",
        SortKey::Folder => "Folder",
    }
}

/// The row over the grid: what is shown and how many, then what can be
/// done with all of it.
pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let wordy = ui.available_width() > WORDY;
    ui.horizontal(|ui| {
        let mut picked: Vec<Msg> = panels(ui).into_iter().collect();
        ui.label(RichText::new(collections::title(library)).strong().size(16.0));
        ui.label(muted(summary(library)));
        picked.extend(offered(library, ui));
        let right = egui::Layout::right_to_left(egui::Align::Center);
        picked.extend(ui.with_layout(right, |ui| buttons(library, wordy, ui)).inner);
        picked
    })
    .inner
}

fn buttons(library: &Library, wordy: bool, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = steady_menu(ui, "View", |ui| view(library, ui)).unwrap_or_default();
    picked.extend(sort_through(library, wordy, ui));
    picked.extend(highlights(library, wordy, ui));
    picked
}

/// Hides the collections, or brings them back.
fn panels(ui: &mut egui::Ui) -> Option<Msg> {
    let button = ui.button("\u{2630}").on_hover_text("Show or hide the collections (B)");
    button.clicked().then(|| looks::Msg::Collections.into())
}

/// What this collection alone offers.
fn offered(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let growing = super::growing::button(library, ui);
    growing.into_iter().chain(keep_best(library, ui)).collect()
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

fn showing(library: &Library, ui: &mut egui::Ui) -> impl Iterator<Item = Msg> {
    let whole = switch(ui, library.looks.whole, ("Whole photos", WHOLE));
    let info = switch(ui, library.looks.info, ("Info panel (I)", INFO));
    let turned = [(whole, looks::Msg::Whole), (info, looks::Msg::Info)];
    turned.into_iter().filter(|(turned, _)| *turned).map(|(_, msg)| msg.into())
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
const INFO: &str = "What is known of the photo in focus, and the fields to change it.";
const WHOLE: &str = "Shows each photo whole rather than filling its square.";

fn size(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let mut size = library.thumb_size;
    let slider = Slider::new(&mut size, THUMB_SIZES.0..=THUMB_SIZES.1).show_value(false);
    ui.label("Thumbnail size");
    let changed = ui.add(slider).on_hover_text("Or Ctrl and scroll over the photos").changed();
    changed.then(|| browse::Msg::ThumbSize(size).into())
}

/// When some photos have partners: a RAW, or a Live Photo's video, kept
/// under the photo that stands for them, or shown on their own.
fn stacking(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    if library.catalog.stacks().is_empty() {
        return None;
    }
    let hover = "Shows a RAW+JPEG pair, or a Live Photo and its video, as one photo. \
                    Stars, tags and moves then apply to the whole stack.";
    let clicked = switch(ui, !library.separate_pairs, ("Stack pairs", hover));
    clicked.then(|| browse::Msg::SeparatePairs(!library.separate_pairs).into())
}

/// While bursts are shown: rejecting all but the best of each.
fn keep_best(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    if library.collection != Collection::Bursts || library.shown.is_empty() {
        return None;
    }
    let hover = "Rejects every photo of each burst but the one marked Best: eyes open, \
                    then sharpest. Photos you picked or rejected are left as they are.";
    let button = ui.small_button("Keep the best of each burst").on_hover_text(hover);
    button.clicked().then(|| judging::Msg::KeepBest.into())
}

/// A button's words beside its sign, or the sign alone where space is short.
fn worded(label: &str, wordy: bool) -> &str {
    if wordy { label } else { label.split(' ').next().unwrap_or(label) }
}

/// Shows only the best and most varied photos of what is shown, or all.
fn highlights(library: &Library, wordy: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let on = library.highlights.is_some();
    let hover = "Shows only the best and most varied photos: those you love, then the \
                    best of each stretch of time, one of each burst or set of look-alikes, \
                    and no rejected, blurry or shut-eyed photos, screenshots or documents.";
    let label = worded("\u{2728} Highlights", wordy);
    let clicked = ui.selectable_label(on, label).on_hover_text(hover).clicked();
    clicked.then(|| browse::Msg::Highlights(!on).into())
}

/// Goes through the chosen photos, or all shown, one at a time.
fn sort_through(library: &Library, wordy: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let (label, hover) = super::sorting::START;
    let button = egui::Button::new(worded(label, wordy));
    let button = ui.add_enabled(!library.shown.is_empty(), button);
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
