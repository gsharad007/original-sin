//! One thumbnail of the grid: the photo filling its square, and what the
//! pointer does there.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, vec2};
use sin_cast::NearestFrom;
use sin_catalog::Entry;

use super::{badges, faces, menu, picture};
use crate::app::Msg;
use crate::app::library::browse::{self, Click};
use crate::app::library::{Library, viewer};
use crate::gallery::{Gallery, Key};
use crate::theme;

/// The round tick in a thumbnail's corner, and how far from it a click
/// still counts.
const TICK: f32 = 9.0;
const TICK_REACH: f32 = 28.0;

/// What photos are drawn from, and where to.
pub(super) struct Scene<'a> {
    pub library: &'a Library,
    pub gallery: &'a Gallery,
    pub ui: &'a egui::Ui,
}

impl Scene<'_> {
    /// Draws the thumbnail of the photo at `at`, and answers the pointer.
    pub(super) fn tile(&self, at: usize, rect: Rect) -> Vec<Msg> {
        let Some(entry) = self.library.catalog.get(at) else { return Vec::new() };
        let id = self.ui.scope_id().with(("tile", at));
        let response = self.ui.interact(rect, id, Sense::CLICK);
        if self.ui.is_rect_visible(rect) {
            self.paint((at, entry), rect, response.hovered());
        }
        response.widget_info(|| egui::WidgetInfo::labeled(BUTTON, true, entry.name()));
        self.respond(at, &response.on_hover_text(about(entry)))
    }

    fn paint(&self, (at, entry): (usize, &Entry), rect: Rect, hovered: bool) {
        let painter = self.ui.painter_at(rect);
        let chosen = self.library.selected.contains(&at);
        let image = if chosen { rect.shrink(7.0) } else { rect };
        if chosen {
            painter.rect_filled(rect, 4.0, theme::ACCENT.gamma_multiply(0.45));
        }
        self.thumbnail(entry, image);
        badges::show(self.library, at, &painter, image);
        self.outline(at, (&painter, rect), hovered);
    }

    /// The line round the photo in focus, and the tick to choose it by.
    fn outline(&self, at: usize, (painter, rect): (&egui::Painter, Rect), hovered: bool) {
        if self.library.focus == Some(at) {
            painter.rect_stroke(rect, 4.0, Stroke::new(2.0, theme::ACCENT), StrokeKind::Inside);
        }
        if hovered || self.library.selected.len() > 1 {
            tick(painter, rect, self.library.selected.contains(&at));
        }
    }

    fn thumbnail(&self, entry: &Entry, image: Rect) {
        let across = image.width() * self.ui.ctx().pixels_per_point();
        let sign = if self.gallery.has_failed(&Key::thumb(entry)) { "?" } else { "" };
        let Some(texture) = self.gallery.thumb(entry, across * self.overhang(entry)) else {
            return picture::placeholder(self.ui, image, sign);
        };
        let place = if self.library.looks.whole { picture::fitted } else { picture::filling };
        let rect = place(self.ui, texture, image, entry.meta.rotation);
        let (size, turns) = (texture.resolution_vec2(), entry.meta.rotation.turns());
        let drawn = faces::Drawn { size, turns, recipe: &entry.meta.develop, rect };
        let painter = self.ui.painter_at(image);
        faces::mark_grouped(self.library, entry.path(), &drawn, &painter);
    }

    /// How many times as long as its square the photo is drawn: filling it,
    /// its longer sides are cut off.
    fn overhang(&self, entry: &Entry) -> f32 {
        let shape = entry.facts.shape.filter(|_| !self.library.looks.whole);
        shape.map_or(1.0, |shape| {
            let (width, height) = (shape.width(), shape.height());
            f32::nearest_from(f64::from(width.max(height)) / f64::from(width.min(height).max(1)))
        })
    }

    fn respond(&self, at: usize, response: &egui::Response) -> Vec<Msg> {
        let mut picked: Vec<Msg> = self.clicked(at, response).into_iter().collect();
        response.context_menu(|ui| picked.extend(menu::photo(self.library, ui)));
        picked
    }

    /// What a click means: opening on the second, choosing on the first,
    /// and choosing beside others on the tick.
    fn clicked(&self, at: usize, response: &egui::Response) -> Option<Msg> {
        let held = self.ui.input(|input| input.modifiers);
        let ticked = on_tick(response);
        let click = Click { at, toggle: held.command || ticked, range: held.shift };
        if response.double_clicked() && !ticked {
            return Some(viewer::Msg::Open(at).into());
        }
        let other = response.secondary_clicked() && !self.library.selected.contains(&at);
        let click = if other { Click::plain(at) } else { click };
        (other || response.clicked()).then(|| browse::Msg::Click(click).into())
    }
}

const BUTTON: egui::Role = egui::Role::Button;

fn on_tick(response: &egui::Response) -> bool {
    let reach = Rect::from_min_size(response.rect.min, egui::Vec2::splat(TICK_REACH));
    response.interact_pointer_pos().is_some_and(|at| reach.contains(at))
}

/// What a photo is called, when it was taken and where.
fn about(entry: &Entry) -> String {
    let place = entry.place_name.as_deref().map(sin_catalog::PlaceName::label);
    let (caption, note) = (entry.caption().map(str::to_owned), entry.meta.note.clone());
    let parts = [Some(entry.name()), entry.when_text(), place, caption, note];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// The round tick that chooses a photo beside those already chosen.
fn tick(painter: &egui::Painter, rect: Rect, chosen: bool) {
    let centre = rect.min + vec2(15.0, 15.0);
    let fill = if chosen { theme::ACCENT } else { Color32::from_black_alpha(110) };
    painter.circle(centre, TICK, fill, Stroke::new(1.5, Color32::WHITE));
    if chosen {
        let font = FontId::proportional(12.0);
        painter.text(centre, Align2::CENTER_CENTER, "\u{2714}", font, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests;
