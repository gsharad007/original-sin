//! Where a photo is on the screen, and what is laid there: one picture of
//! all of it, and the pieces of it at its own size over that once it is
//! looked at more closely.

use eframe::egui::{self, Pos2, Rect, TextureHandle, Vec2, pos2};
use sin_cast::NearestFrom;
use sin_catalog::{Develop, Entry, Rotation};

mod pieces;

use pieces::{held, pieces, share};

use super::Drawn;
use super::sharp::{self, Here};
use crate::app::library::{Viewer, Zoom};
use crate::gallery::{Gallery, Key, Look};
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
        let (rotation, dots) = (entry.meta.rotation, ui.ctx().pixels_per_point());
        let turned = picture::turned(size, rotation);
        let fitted = picture::fit_scale(turned, pane.size(), 1.0);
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
    /// shown larger than drawn. Asks for those not here yet, for which a
    /// picture drawn while a slider moved may stand in.
    pub(super) fn lay_pieces(&self, gallery: &Gallery, look: &Look, ui: &egui::Ui) {
        let Some(view) = self.in_view(ui) else { return };
        let is_whole_here = gallery.holds(&Key::Full(look.clone(), self.across));
        let covering = gallery.covering(look, held(view, self.size));
        let covering = covering.filter(|(key, _)| !is_whole_here || key.look() == Some(look));
        self.lay(covering, view, ui);
        for (key, piece) in self.pieces(look, view) {
            self.lay(gallery.get_with_key(&key), piece, ui);
        }
    }

    /// Lays what is in view at the photo's own size while a slider moves,
    /// with the newest edits it is here with, and asks for it with those of
    /// `look`. Until there is any, the pieces with the saved edits do.
    ///
    /// False if there is no time for it within `budget` milliseconds, if the
    /// photo is shown no larger than drawn, or if its shape changes.
    pub(super) fn lay_live(
        &self,
        (gallery, budget): (&Gallery, Option<u32>),
        [look, saved]: [&Look; 2],
        ui: &egui::Ui,
    ) -> bool {
        let is_in_time = |view: &Rect| gallery.has_time_for(held(*view, self.size), budget);
        let view = self.in_view(ui).filter(|_| look.is_shaped_as(saved));
        let Some(view) = view.filter(is_in_time) else { return false };
        let part = held(view, self.size);
        gallery.want(&Key::Part(look.clone(), part));
        match gallery.covering(look, part) {
            None => self.lay_saved(gallery, [look, saved], ui),
            newest => self.lay(newest, view, ui),
        }
        true
    }

    /// Lays the pieces in view that are here with the `saved` edits, for as
    /// long as there is nothing newer, unless `look` changes the shape.
    pub(super) fn lay_saved(&self, gallery: &Gallery, [look, saved]: [&Look; 2], ui: &egui::Ui) {
        let view = self.in_view(ui).filter(|_| look.is_shaped_as(saved));
        for (key, piece) in view.into_iter().flat_map(|view| self.pieces(saved, view)) {
            self.lay(gallery.here(&key).map(|texture| (&key, texture)), piece, ui);
        }
    }

    /// The part of the photo in view, if it is shown larger than drawn.
    fn in_view(&self, ui: &egui::Ui) -> Option<Rect> {
        let shown = self.rect.size().max_elem() * ui.ctx().pixels_per_point();
        let enough = f32::nearest_from(self.across) * STRETCH;
        let is_soft = shown.min(self.size.max_elem()) > enough && !sharp::is_too_large(self.size);
        let seen = self.rect.intersect(self.pane);
        (is_soft && seen.is_positive()).then(|| self.on_photo(seen))
    }

    /// The pieces of the photo with these edits that show some of `view`,
    /// and what each shows.
    fn pieces(&self, look: &Look, view: Rect) -> impl Iterator<Item = (Key, Rect)> {
        let seen = pieces(self.size).filter(move |piece| piece.intersects(view));
        seen.map(move |piece| (Key::Part(look.clone(), held(piece, self.size)), piece))
    }

    /// Lays this piece of the photo from a picture of a part that holds it,
    /// if there is one.
    fn lay(&self, picture: Option<(&Key, &TextureHandle)>, piece: Rect, ui: &egui::Ui) {
        let Some((Key::Part(_, part), texture)) = picture else { return };
        let turned = Turned { texture, seen: share(piece, *part), rotation: self.rotation };
        turned.paint(self.on_screen(piece), &ui.painter_at(self.pane));
    }

    /// Where a part of the screen is on the photo, before its turns.
    fn on_photo(&self, part: Rect) -> Rect {
        let turn = picture::turning(self.rotation).inverse();
        let unturned = picture::turned(self.rect.size(), self.rotation);
        let scale = self.size / unturned;
        let place =
            |at: Pos2| ((turn * (at - self.rect.center()) + unturned / 2.0) * scale).to_pos2();
        let whole = Rect::from_min_size(Pos2::ZERO, self.size);
        Rect::from_two_pos(place(part.min), place(part.max)).intersect(whole)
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

#[cfg(test)]
mod tests;
