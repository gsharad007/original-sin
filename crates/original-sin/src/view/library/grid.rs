//! The thumbnail grid. Only the rows on screen are drawn, so a library of a
//! hundred thousand photos scrolls as smoothly as one of a hundred.

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, ScrollArea, Sense, Stroke, StrokeKind, vec2,
};
use sin_catalog::{Entry, Flag, Label, Part, stacks};

use super::{faces, keys, menu, picture};
use crate::app::Msg;
use crate::app::library::browse::{self, Click};
use crate::app::library::{Library, viewer};
use crate::gallery::{Gallery, Key};
use crate::theme;

const GAP: f32 = 8.0;
const CAPTION: f32 = 20.0;

pub(super) fn show(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    if library.shown.is_empty() {
        return empty(ui);
    }
    let columns = columns(library.thumb_size, ui.available_width());
    let row_height = library.thumb_size + CAPTION + GAP;
    let rows = library.shown.len().div_ceil(columns);
    let state = ui.scope_id().with("grid-state");
    let area = follow_focus(library, ui, state, (columns, row_height));
    let mut messages = Vec::new();
    let output = area.show_rows(ui, row_height, rows, |ui, range| {
        for row in range.clone() {
            messages.extend(show_row(library, gallery, ui, row * columns..((row + 1) * columns)));
        }
        range
    });
    let seen = (output.inner.start, output.inner.end.saturating_sub(1).max(output.inner.start));
    ui.data_mut(|d| d.insert_temp(state, (library.focus, seen)));
    messages.extend(keys::grid(library, columns, ui));
    messages
}

fn empty(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.centered_and_justified(|ui| {
        ui.label(super::muted("Nothing here. Try another collection or search."));
    });
    Vec::new()
}

/// A scroll area that jumps to the focused photo when the focus has moved
/// somewhere off screen.
fn follow_focus(
    library: &Library,
    ui: &egui::Ui,
    state: egui::Id,
    (columns, row_height): (usize, f32),
) -> ScrollArea {
    let (seen_focus, seen_rows): (Option<usize>, (usize, usize)) =
        ui.data(|d| d.get_temp(state)).unwrap_or_default();
    let area = ScrollArea::vertical().auto_shrink(false);
    let focus_row = library
        .focus
        .and_then(|at| library.shown.iter().position(|&s| s == at))
        .map(|p| p / columns);
    let moved =
        |row: &usize| seen_focus != library.focus && !(seen_rows.0..seen_rows.1).contains(row);
    match focus_row.filter(moved) {
        Some(row) => area.vertical_scroll_offset(row_offset(row, row_height)),
        None => area,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a small positive count"
)]
fn columns(size: f32, width: f32) -> usize {
    ((width + GAP) / (size + GAP)).floor().max(1.0) as usize
}

#[expect(clippy::cast_precision_loss, reason = "screen offsets")]
fn row_offset(row: usize, height: f32) -> f32 {
    row as f32 * height
}

fn show_row(
    library: &Library,
    gallery: &Gallery,
    ui: &mut egui::Ui,
    range: std::ops::Range<usize>,
) -> Vec<Msg> {
    let indices =
        library.shown.get(range.start..range.end.min(library.shown.len())).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        indices.iter().flat_map(|&at| tile(library, gallery, ui, at)).collect()
    })
    .inner
}

fn tile(library: &Library, gallery: &Gallery, ui: &mut egui::Ui, at: usize) -> Vec<Msg> {
    let Some(entry) = library.catalog.get(at) else { return Vec::new() };
    let size = library.thumb_size;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size + CAPTION), Sense::click());
    if ui.is_rect_visible(rect) {
        paint_tile(library, gallery, ui, (at, entry), rect);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, entry.name())
    });
    let response = response.on_hover_text(entry.path().display().to_string());
    respond(library, at, &response, ui)
}

fn paint_tile(
    library: &Library,
    gallery: &Gallery,
    ui: &egui::Ui,
    (at, entry): (usize, &Entry),
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    if library.selected.contains(&at) {
        painter.rect_filled(rect, 8.0, theme::ACCENT.gamma_multiply(0.35));
    }
    if library.focus == Some(at) {
        painter.rect_stroke(rect, 8.0, Stroke::new(2.0, theme::ACCENT), StrokeKind::Inside);
    }
    let image = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width())).shrink(6.0);
    thumbnail(library, gallery, ui, entry, image);
    badges(&painter, entry, image);
    judged_marks(library, at, &painter, image);
    let name_at = egui::pos2(rect.center().x, rect.bottom() - CAPTION / 2.0);
    painter.text(
        name_at,
        Align2::CENTER_CENTER,
        short(&entry.name(), rect.width()),
        FontId::proportional(11.0),
        theme::MUTED,
    );
}

fn thumbnail(library: &Library, gallery: &Gallery, ui: &egui::Ui, entry: &Entry, image: Rect) {
    match gallery.get(&Key::thumb(entry)) {
        Some(texture) => {
            let rect = picture::fitted(ui, texture, image, entry.meta.rotation);
            let (size, turns) = (texture.resolution_vec2(), entry.meta.rotation.turns());
            let drawn = faces::Drawn { size, turns, recipe: &entry.meta.develop, rect };
            faces::mark_grouped(library, entry.path(), &drawn, &ui.painter_at(image));
        }
        None if entry.is_video() => picture::placeholder(ui, image, "\u{25b6}"),
        None if gallery.has_failed(&Key::thumb(entry)) => picture::placeholder(ui, image, "?"),
        None => picture::placeholder(ui, image, "\u{2026}"),
    }
}

/// The marks the library's own judgement puts on a photo: the best of a
/// burst, and what its stack keeps under it.
fn judged_marks(library: &Library, at: usize, painter: &egui::Painter, image: Rect) {
    best_mark(library.best_shots.contains(&at), painter, image);
    if let Some(text) = stack_mark(library, at) {
        let top = (image.center_top() + vec2(0.0, 2.0), Align2::CENTER_TOP);
        mark(painter, top, text, Color32::WHITE);
    }
}

/// The mark on the best photo of a burst.
fn best_mark(best: bool, painter: &egui::Painter, image: Rect) {
    if !best {
        return;
    }
    let corner = (image.right_bottom() + vec2(-4.0, -2.0), Align2::RIGHT_BOTTOM);
    mark(painter, corner, "Best", theme::ACCENT);
}

/// What a stacked photo keeps under it: its RAW, its Live Photo's video
/// or both.
fn stack_mark(library: &Library, at: usize) -> Option<&'static str> {
    if library.separate_pairs {
        return None;
    }
    let parts = library.catalog.stacks().partners(at).iter();
    let parts = parts.filter_map(|&partner| library.catalog.get(partner).and_then(stacks::part));
    let (raw, live) = parts.fold((false, false), |(raw, live), part| {
        (raw || part == Part::Raw, live || part == Part::Live)
    });
    match (raw, live) {
        (true, true) => Some("RAW+LIVE"),
        (true, false) => Some("RAW"),
        (false, true) => Some("LIVE"),
        (false, false) => None,
    }
}

/// A small mark in one corner of a thumbnail.
fn mark(painter: &egui::Painter, (at, align): (egui::Pos2, Align2), text: &str, color: Color32) {
    painter.text(at, align, text, FontId::proportional(13.0), color);
}

const fn flag_mark(flag: Flag) -> Option<(&'static str, Color32)> {
    match flag {
        Flag::Picked => Some(("\u{2691}", Color32::from_rgb(52, 211, 153))),
        Flag::Rejected => Some(("\u{2716}", theme::DANGER)),
        Flag::Unflagged => None,
    }
}

fn badges(painter: &egui::Painter, entry: &Entry, image: Rect) {
    let meta = &entry.meta;
    if meta.favorite {
        let corner = (image.right_top() + vec2(-4.0, 2.0), Align2::RIGHT_TOP);
        mark(painter, corner, "\u{2665}", Color32::from_rgb(244, 63, 94));
    }
    if let Some((text, color)) = flag_mark(meta.flag) {
        mark(painter, (image.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP), text, color);
    }
    if meta.rating.stars() > 0 {
        let stars = "\u{2605}".repeat(usize::from(meta.rating.stars()));
        let corner = (image.left_bottom() + vec2(4.0, -2.0), Align2::LEFT_BOTTOM);
        mark(painter, corner, &stars, Color32::from_rgb(251, 191, 36));
    }
    bottom_marks(painter, entry, image);
}

/// The video mark and the colour label along the bottom.
fn bottom_marks(painter: &egui::Painter, entry: &Entry, image: Rect) {
    if entry.is_video() {
        let corner = (image.right_bottom() + vec2(-4.0, -2.0), Align2::RIGHT_BOTTOM);
        mark(painter, corner, "\u{25b6}", Color32::WHITE);
    }
    if let Some(label) = entry.meta.label {
        let stripe = Rect::from_min_max(
            image.left_bottom() + vec2(0.0, 2.0),
            image.right_bottom() + vec2(0.0, 5.0),
        );
        painter.rect_filled(stripe, 2.0, label_color(label));
    }
}

pub(crate) const fn label_color(label: Label) -> Color32 {
    match label {
        Label::Red => Color32::from_rgb(239, 68, 68),
        Label::Yellow => Color32::from_rgb(234, 179, 8),
        Label::Green => Color32::from_rgb(34, 197, 94),
        Label::Blue => Color32::from_rgb(59, 130, 246),
        Label::Purple => Color32::from_rgb(168, 85, 247),
    }
}

fn short(name: &str, width: f32) -> String {
    let fits = (width / 7.0).max(4.0);
    let limit = format!("{fits:.0}").parse::<usize>().unwrap_or(8);
    if name.chars().count() <= limit {
        return name.to_owned();
    }
    let kept: String = name.chars().take(limit.saturating_sub(1)).collect();
    format!("{kept}\u{2026}")
}

fn respond(library: &Library, at: usize, response: &egui::Response, ui: &egui::Ui) -> Vec<Msg> {
    let modifiers = ui.input(|input| input.modifiers);
    let mut messages = Vec::new();
    if response.double_clicked() {
        messages.push(viewer::Msg::Open(at).into());
    } else if response.clicked() {
        messages.push(
            browse::Msg::Click(Click { at, toggle: modifiers.command, range: modifiers.shift })
                .into(),
        );
    } else if response.secondary_clicked() && !library.selected.contains(&at) {
        messages.push(browse::Msg::Click(Click::plain(at)).into());
    }
    response.context_menu(|ui| messages.extend(menu::photo(library, ui)));
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_shortened_to_fit() {
        assert_eq!(short("a.jpg", 140.0), "a.jpg");
        assert!(short("a-very-long-file-name-indeed.jpg", 70.0).ends_with('\u{2026}'));
        assert_eq!(columns(100.0, 50.0), 1);
        assert_eq!(columns(100.0, 432.0), 4);
    }

    #[test]
    fn a_stack_is_marked_by_what_it_keeps_under_its_photo() {
        use crate::app::library::testing::library;
        let mut library = library(&["a.jpg", "a.cr3", "b.jpg", "b.mov", "c.dng", "c.jpg", "c.mov"]);
        let find = |library: &Library, name: &str| {
            library.catalog.find(std::path::Path::new(name)).expect(name)
        };
        let marks = ["a.jpg", "b.jpg", "c.jpg", "a.cr3"]
            .map(|name| stack_mark(&library, find(&library, name)));
        assert_eq!(marks, [Some("RAW"), Some("LIVE"), Some("RAW+LIVE"), None]);
        library.separate_pairs = true;
        assert_eq!(stack_mark(&library, find(&library, "a.jpg")), None);
    }
}
