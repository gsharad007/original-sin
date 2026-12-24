//! The thumbnail grid. Only the rows on screen are drawn, so a library of a
//! hundred thousand photos scrolls as smoothly as one of a hundred.

use std::sync::Arc;

use eframe::egui::{self, Align2, FontId, Pos2, Rect, ScrollArea, vec2};
use sin_catalog::when::whole_month;
use sin_catalog::{Collection, Entry, SortKey};

use super::copies;
use super::fixed::pane;
use super::keys;
use super::layout::{GAP, HEADING, Layout, Period, Row, squares};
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
    let width = ui.available_width() - ui.spacing().scroll.allocated_width();
    let layout = laid_out(library, squares(width, library.thumb_size), ui);
    let seen = last_seen(ui);
    let mut messages = Vec::new();
    let output = follow_focus(library, &layout, seen).show_viewport(ui, |ui, view| {
        ui.set_height(layout.height);
        let (scene, rows) = (Scene { library, gallery, ui }, layout.between(view.y_range()).iter());
        messages.extend(rows.flat_map(|row| show_row(&scene, &layout, row)));
        view
    });
    let view = output.inner.y_range();
    see(Seen { focus: library.focus, top: view.min, bottom: view.max }, ui);
    note_month((library, &layout), view.min, ui);
    messages.extend(sizing(library, output.inner_rect, ui));
    messages.extend(keys::grid(keys::Laid { library, layout: &layout, view }, ui));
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
        Layout::by_period(&periods(library), squares)
    } else if let Some(runs) = grouped(library).then(|| copies::runs(library)).flatten() {
        Layout::by_run(runs, squares)
    } else {
        Layout::plain(library.shown.len(), squares)
    }
}

/// Whether the photos are shown in the order they were taken.
fn by_date(library: &Library) -> bool {
    library.sort.key == SortKey::Date && !grouped(library) && !library.by_description
}

/// Whether the photos are shown in groups that belong together.
const fn grouped(library: &Library) -> bool {
    matches!(library.collection, Collection::Duplicates | Collection::Bursts)
}

/// The month each photo was taken in, or what is known of when it was.
fn periods(library: &Library) -> Vec<Period> {
    let entries = library.shown.iter().map(|&at| library.catalog.get(at));
    entries.map(|entry| entry.and_then(Entry::days).map(whole_month)).collect()
}

/// Why there is nothing here, and the way on.
fn empty(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let (why, way, msg) = way_on(library);
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(super::muted(why).size(16.0));
        let on = ui.button(way).clicked().then_some(msg);
        on.into_iter().chain(restore(library, ui)).collect()
    })
    .inner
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

/// A scroll area that brings the focused photo into view when the focus
/// has moved somewhere off screen, scrolling no further than it must.
fn follow_focus(library: &Library, layout: &Layout, seen: Seen) -> ScrollArea {
    let area = pane("grid");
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
    let above = row.heading.as_ref().map_or(GAP, |_| HEADING);
    if row.top < seen.top {
        return Some((row.top - above).max(0.0));
    }
    let bottom = row.top + side + GAP;
    (bottom > seen.bottom).then_some(bottom - (seen.bottom - seen.top))
}

fn show_row(scene: &Scene<'_>, layout: &Layout, row: &Row) -> Vec<Msg> {
    let origin = scene.ui.max_rect().min + vec2(0.0, row.top);
    if let Some(name) = &row.heading {
        heading(name, origin - vec2(-2.0, HEADING / 2.0), scene.ui);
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

/// The months at the top of the grid as it was last drawn.
pub(super) fn month_in_view(ui: &egui::Ui) -> Option<String> {
    ui.data(|data| data.get_temp::<Option<String>>(month_id())).flatten()
}

fn month_id() -> egui::Id {
    egui::Id::unique("month-in-view")
}

/// Notes the months at the top of the view for the row above to say.
fn note_month((library, layout): (&Library, &Layout), top: f32, ui: &egui::Ui) {
    let rows = layout.rows.iter().take_while(|row| row.top - HEADING <= top + 1.0);
    let month = rows.filter_map(|row| row.heading.as_deref()).last();
    let month = month.filter(|_| by_date(library)).map(ToOwned::to_owned);
    if month != month_in_view(ui) {
        ui.data_mut(|data| data.insert_temp(month_id(), month));
        ui.ctx().request_repaint();
    }
}

/// Ctrl and the wheel, or a pinch, over the photos changes their size.
fn sizing(library: &Library, area: Rect, ui: &egui::Ui) -> Option<Msg> {
    let zoom = ui.input(egui::InputState::zoom_delta);
    let over = ui.rect_contains_pointer(area) && (zoom - 1.0).abs() > f32::EPSILON;
    over.then(|| browse::Msg::ThumbSize(library.thumb_size * zoom).into())
}
