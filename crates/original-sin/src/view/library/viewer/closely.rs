//! Where a photo is on the screen, and what is laid there: one picture of
//! all of it, and the pieces of it at its own size over that once it is
//! looked at more closely.

use eframe::egui::{self, Pos2, Rect, Vec2, pos2, vec2};
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_catalog::{Develop, Entry, Rotation};

use super::Drawn;
use super::sharp::{self, Here};
use crate::app::library::{Viewer, Zoom};
use crate::gallery::{Gallery, Key, Look, PART_MARGIN, PART_SIDE};
use crate::view::library::picture::{self, Turned};

/// How much larger than drawn, as a share, a photo is shown before its
/// pieces are fetched.
const STRETCH: f32 = 1.02;

/// A photo of `size` before its turns, all of which would be in `rect` after
/// them, seen through `pane`.
pub(super) struct Closely {
    pub(super) size: Vec2,
    pub(super) rect: Rect,
    pub(super) pane: Rect,
    pub(super) rotation: Rotation,
    /// The scale at which all of it shows, no larger than it is.
    pub(super) fitted: f32,
    /// How many pixels long one picture of all of it is drawn.
    pub(super) across: u32,
}

impl Closely {
    /// The photo as `view` shows it. At 100% each of its pixels takes one of
    /// the screen's.
    pub(super) fn new(
        (entry, size): (&Entry, Vec2),
        view: &Viewer,
        pane: Rect,
        ui: &egui::Ui,
    ) -> Self {
        let rotation = entry.meta.rotation;
        let turned = picture::turned(size, rotation);
        let fitted = picture::fit_scale(turned, pane.size(), 1.0);
        let dots = ui.ctx().pixels_per_point();
        let scale = if let Zoom::Scale(scale) = view.zoom { scale / dots } else { fitted };
        let centre = pane.center() + Vec2::new(view.pan.0, view.pan.1);
        let rect = sharp::aligned(Rect::from_center_size(centre, turned * scale), ui);
        let across = sharp::across(entry, size, (scale * dots, fitted * dots));
        Self { size, rect, pane, rotation, fitted, across }
    }

    pub(super) fn drawn(&self, ui: &egui::Ui) -> Drawn {
        let fitted = self.fitted * ui.ctx().pixels_per_point();
        let turns = self.rotation.turns();
        Drawn { fitted, rect: Some(self.rect), size: self.size, turns }
    }

    /// Lays one picture of all of it, to be shown with the edits in `recipe`.
    /// One drawn when it was cropped otherwise is laid where it belongs.
    pub(super) fn lay_whole(&self, (here, recipe): (Here<'_>, &Develop), ui: &egui::Ui) {
        let place = self.on_screen(self.part_in(here.recipe, recipe));
        let own = picture::turned(here.texture.resolution_vec2(), self.rotation);
        let painter = ui.painter_at(self.rect.expand(1.0).intersect(self.pane));
        let whole = Turned { texture: here.texture, seen: picture::ALL, rotation: self.rotation };
        whole.paint(sharp::snapped(place, own, ui), &painter);
    }

    /// Which part of the photo as `recipe` crops it another one's crop shows.
    fn part_in(&self, other: &Develop, recipe: &Develop) -> Rect {
        let (from, all) = (crop(recipe), crop(other));
        let place = |at: Pos2| ((at - from.min) / from.size() * self.size).to_pos2();
        Rect::from_min_max(place(all.min), place(all.max))
    }

    /// Lays the pieces in view at the photo's own size over it, if it is
    /// shown larger than drawn. Asks for those not here yet.
    pub(super) fn lay_pieces(&self, gallery: &Gallery, look: &Look, ui: &egui::Ui) {
        for (at, part) in self.pieces_in_view(ui) {
            if let Some(texture) = gallery.get(&Key::Part(look.clone(), at)) {
                let seen = within_margins(part, texture.resolution_vec2());
                let piece = Turned { texture, seen, rotation: self.rotation };
                piece.paint(self.on_screen(part), &ui.painter_at(self.pane));
            }
        }
    }

    fn pieces_in_view(&self, ui: &egui::Ui) -> impl Iterator<Item = ((u32, u32), Rect)> {
        let shown = self.rect.size().max_elem() * ui.ctx().pixels_per_point();
        let enough = f32::nearest_from(self.across) * STRETCH;
        let is_soft = shown.min(self.size.max_elem()) > enough && !sharp::is_too_large(self.size);
        let pieces = is_soft.then(|| parts(self.size)).into_iter().flatten();
        pieces.filter(|(_, part)| self.on_screen(*part).intersects(self.pane))
    }

    /// Where a part of the photo is on the screen, after its turns.
    fn on_screen(&self, part: Rect) -> Rect {
        let turn = picture::turning(self.rotation);
        let unturned = picture::turned(self.rect.size(), self.rotation);
        let scale = unturned / self.size;
        let place = |at: Pos2| self.rect.center() + turn * (at.to_vec2() * scale - unturned / 2.0);
        Rect::from_two_pos(place(part.min), place(part.max))
    }
}

/// The part of the camera picture shown, as shares of it.
fn crop(recipe: &Develop) -> Rect {
    let [left, top, right, bottom] = recipe.mapping(1.0, 1.0).crop().map(f32::nearest_from);
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
}

/// The share of a piece's picture, which has some of those round it too, that
/// shows its own `part` of the photo.
fn within_margins(part: Rect, picture: Vec2) -> Rect {
    let margin = |start: f32| if start > 0.0 { f32::nearest_from(PART_MARGIN) } else { 0.0 };
    let from = vec2(margin(part.min.x), margin(part.min.y));
    Rect::from_min_size((from / picture).to_pos2(), part.size() / picture)
}

/// The pieces a photo of this size is cut in: the column and row of each,
/// with the part of the photo it shows.
fn parts(size: Vec2) -> impl Iterator<Item = ((u32, u32), Rect)> {
    let each = f32::nearest_from(PART_SIDE);
    let [columns, rows] = [size.x, size.y].map(|side| u32::saturating_from((side / each).ceil()));
    let all = (0..rows).flat_map(move |row| (0..columns).map(move |column| (column, row)));
    all.map(move |(column, row)| {
        let from = vec2(f32::nearest_from(column), f32::nearest_from(row)) * each;
        let square = Rect::from_min_size(from.to_pos2(), Vec2::splat(each));
        ((column, row), square.intersect(Rect::from_min_size(Pos2::ZERO, size)))
    })
}

#[cfg(test)]
mod tests;
