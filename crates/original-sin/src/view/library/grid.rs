//! The thumbnail grid. Only the rows on screen are drawn, so a library of a
//! hundred thousand photos scrolls as smoothly as one of a hundred.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, ScrollArea, vec2};
use sin_catalog::{Collection, Entry, SortKey};

use super::keys;
use super::layout::{GAP, HEADING, Layout, Month, Row, name_of, squares};
use super::tile::Scene;
use crate::app::library::{Library, browse};
use crate::app::{Msg, Tab};
use crate::gallery::Gallery;

/// How the grid was last laid out, and for what.
type Kept = ((u64, usize, u32), Arc<Layout>);

/// What the grid showed in the last frame: the photo in focus, and the
/// upper and lower edge of the part in view.
#[derive(Clone, Copy, Default)]
struct Seen {
    focus: Option<usize>,
    top: f32,
    bottom: f32,
}

pub(super) fn show(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    if library.shown.is_empty() {
        return empty(library, ui);
    }
    let layout = laid_out(library, squares(ui.available_width(), library.thumb_size), ui);
    let seen = last_seen(ui);
    let mut messages = Vec::new();
    let output = follow_focus(library, &layout, seen).show_viewport(ui, |ui, view| {
        ui.set_height(layout.height);
        let (scene, rows) = (Scene { library, gallery, ui }, layout.between(view.y_range()).iter());
        messages.extend(rows.flat_map(|row| show_row(&scene, &layout, row)));
        view
    });
    let (top, bottom) = (output.inner.top(), output.inner.bottom());
    see(Seen { focus: library.focus, top, bottom }, ui);
    if just_scrolled((top - seen.top).abs() > 2.0, ui) {
        scrolled_to(&layout, (top, output.inner_rect), ui);
    }
    messages.extend(sizing(library, output.inner_rect, ui));
    messages.extend(keys::grid(library, &layout, ui));
    messages
}

fn last_seen(ui: &egui::Ui) -> Seen {
    let id = ui.scope_id().with("grid-seen");
    ui.data(|data| data.get_temp(id)).unwrap_or_default()
}

fn see(now: Seen, ui: &egui::Ui) {
    let id = ui.scope_id().with("grid-seen");
    ui.data_mut(|data| data.insert_temp(id, now));
}

/// The layout from the last frame, or a new one when what is shown or the
/// space for it changed.
fn laid_out(library: &Library, (columns, side): (usize, f32), ui: &egui::Ui) -> Arc<Layout> {
    let id = ui.scope_id().with("grid-layout");
    let key = (library.arranged, columns, side.to_bits());
    if let Some(kept) = ui.data(|data| data.get_temp::<Kept>(id)).filter(|kept| kept.0 == key) {
        return kept.1;
    }
    let layout = Arc::new(new_layout(library, (columns, side)));
    ui.data_mut(|data| data.insert_temp(id, (key, Arc::clone(&layout))));
    layout
}

fn new_layout(library: &Library, squares: (usize, f32)) -> Layout {
    if by_date(library) {
        Layout::by_month(&months(library), squares)
    } else {
        Layout::plain(library.shown.len(), squares)
    }
}

/// Whether the photos are shown in the order they were taken.
fn by_date(library: &Library) -> bool {
    let grouped = matches!(library.collection, Collection::Duplicates | Collection::Bursts);
    library.sort.key == SortKey::Date && !grouped && !library.by_description
}

fn months(library: &Library) -> Vec<Month> {
    let entries = library.shown.iter().map(|&at| library.catalog.get(at));
    let date = |entry: Option<&Entry>| entry.and_then(Entry::date);
    entries.map(|entry| date(entry).map(|date| (date.year(), u8::from(date.month())))).collect()
}

/// Why there is nothing here, and the way on.
fn empty(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let (why, way, msg) = way_on(library);
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(super::muted(why).size(16.0));
        ui.button(way).clicked().then_some(msg).into_iter().collect()
    })
    .inner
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

/// A scroll area that brings the focused photo into view when the focus
/// has moved somewhere off screen, scrolling no further than it must.
fn follow_focus(library: &Library, layout: &Layout, seen: Seen) -> ScrollArea {
    let area = ScrollArea::vertical().auto_shrink(false);
    if seen.focus == library.focus || seen.bottom <= seen.top {
        return area;
    }
    let position = library.focus.and_then(|at| library.shown.iter().position(|&shown| shown == at));
    let row = position.and_then(|at| layout.row_of(at)).and_then(|row| layout.rows.get(row));
    match row.and_then(|row| offset_for(row, layout.side, seen)) {
        Some(offset) => area.vertical_scroll_offset(offset),
        None => area,
    }
}

/// Where to scroll so that all of a row is seen; `None` when it already is.
fn offset_for(row: &Row, side: f32, seen: Seen) -> Option<f32> {
    let above = row.heading.map_or(GAP, |_| HEADING);
    if row.top < seen.top {
        return Some((row.top - above).max(0.0));
    }
    let bottom = row.top + side + GAP;
    (bottom > seen.bottom).then_some(bottom - (seen.bottom - seen.top))
}

fn show_row(scene: &Scene<'_>, layout: &Layout, row: &Row) -> Vec<Msg> {
    let origin = scene.ui.max_rect().min + vec2(0.0, row.top);
    if let Some(named) = row.heading {
        heading(&name_of(named), origin - vec2(-2.0, HEADING / 2.0), scene.ui);
    }
    let shown = scene.library.shown.iter().skip(row.first).take(row.count).enumerate();
    let place = |column| origin + vec2(layout.left(column), 0.0);
    let square = |column| Rect::from_min_size(place(column), egui::Vec2::splat(layout.side));
    shown.flat_map(|(column, &at)| scene.tile(at, square(column))).collect()
}

fn heading(name: &str, at: Pos2, ui: &egui::Ui) {
    let (font, colour) = (FontId::proportional(15.0), ui.visuals().text_color());
    ui.painter().text(at, Align2::LEFT_CENTER, name, font, colour);
}

/// Whether the grid is scrolling, or stopped less than a moment ago.
fn just_scrolled(moved: bool, ui: &egui::Ui) -> bool {
    let id = ui.scope_id().with("grid-scrolled");
    let now = ui.input(|input| input.time);
    if moved {
        ui.data_mut(|data| data.insert_temp(id, now));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(850));
    }
    ui.data(|data| data.get_temp::<f64>(id)).is_some_and(|then| now - then < 0.8)
}

/// Says the month at the top of the view, beside the scroll bar.
fn scrolled_to(layout: &Layout, (top, area): (f32, Rect), ui: &egui::Ui) {
    let rows = layout.rows.iter().take_while(|row| row.top - HEADING <= top + 1.0);
    if let Some(named) = rows.filter_map(|row| row.heading).last() {
        pill(&name_of(named), area.right_top() + vec2(-14.0, 14.0), ui);
    }
}

fn pill(text: &str, corner: Pos2, ui: &egui::Ui) {
    let painter = ui.painter();
    let font = FontId::proportional(14.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let place = Align2::RIGHT_TOP.anchor_size(corner, galley.size());
    painter.rect_filled(place.expand2(vec2(12.0, 6.0)), 14.0, Color32::from_black_alpha(200));
    painter.galley(place.min, galley, Color32::WHITE);
}

/// Ctrl and the wheel, or a pinch, over the photos changes their size.
fn sizing(library: &Library, area: Rect, ui: &egui::Ui) -> Option<Msg> {
    let zoom = ui.input(egui::InputState::zoom_delta);
    let over = ui.rect_contains_pointer(area) && (zoom - 1.0).abs() > f32::EPSILON;
    over.then(|| browse::Msg::ThumbSize(library.thumb_size * zoom).into())
}
