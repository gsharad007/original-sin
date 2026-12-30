//! How big a photo is and how big to have it drawn, so that each of its
//! pixels falls on one of the screen's.

use std::time::Duration;

use eframe::egui::{self, Rect, TextureHandle, Vec2, vec2};
use sin_cast::{NearestFrom, SaturatingFrom, pixel_count};
use sin_catalog::{Develop, Entry};

use crate::app::library::Library;
use crate::gallery::Key;

/// How long the edits shown must stay the same, in seconds, before the photo
/// is drawn as sharp as it can be while a slider is still held.
const REST: f64 = 0.15;
/// The most pixels of a photo looked at piece by piece: a larger one takes
/// more memory than many computers have to spare, and is drawn at
/// [`LARGEST_SIDE`] instead.
const MOST_PIXELS: f32 = 64e6;
const LARGEST_SIDE: u32 = 5120;
/// How long a side a photo is drawn at when its own size is not known.
const UNKNOWN_SIDE: u32 = 2560;
/// A picture there is of a photo now.
#[derive(Clone, Copy)]
pub(super) struct Here<'a> {
    pub(super) texture: &'a TextureHandle,
    /// The edits it was drawn with.
    pub(super) recipe: &'a Develop,
    /// Whether it is more than a thumbnail.
    pub(super) is_whole: bool,
}

impl<'a> Here<'a> {
    pub(super) fn of((key, texture): (&'a Key, &'a TextureHandle)) -> Option<Self> {
        let recipe = &key.look()?.develop;
        Some(Self { texture, recipe, is_whole: matches!(key, Key::Full(..)) })
    }

    /// How big the camera picture is, in proportion, as the camera was held.
    fn camera(&self) -> (f64, f64) {
        let size = self.texture.resolution_vec2();
        self.recipe.camera_shape(f64::from(size.x), f64::from(size.y))
    }
}

/// The size of the photo with its edits, before the user's quarter turns.
pub(super) fn full_size(entry: &Entry, recipe: &Develop, here: Option<Here<'_>>) -> Vec2 {
    let (width, height) = camera_size(entry, here);
    let (width, height) = recipe.shape(width, height);
    let whole = |side: f64| f32::nearest_from(pixel_count(side));
    vec2(whole(width), whole(height))
}

/// The size of the camera picture. The photo's own is known before the
/// camera's turning of it, which a picture of it tells unless it is square;
/// if it is not known at all, it is taken from the picture.
fn camera_size(entry: &Entry, here: Option<Here<'_>>) -> (f64, f64) {
    let seen = here.as_ref().map(Here::camera);
    let Some(shape) = entry.facts.shape else {
        return enlarged(seen.unwrap_or((1.0, 1.0)), here.is_some_and(|here| here.is_whole));
    };
    let own = (f64::from(shape.width()), f64::from(shape.height()));
    let held = |(width, height): (f64, f64)| width.total_cmp(&height);
    let is_turned = seen.is_some_and(|seen| held(seen) == held(own).reverse());
    if is_turned { (own.1, own.0) } else { own }
}

/// The size a photo of unknown size is taken to be, from that of a picture
/// of it: that, or if it is a thumbnail, as large as it will be drawn.
fn enlarged((width, height): (f64, f64), is_whole: bool) -> (f64, f64) {
    let factor = if is_whole { 1.0 } else { f64::from(UNKNOWN_SIDE) / width.max(height) };
    (width * factor, height * factor)
}

/// The rectangle moved by less than a pixel to start on one of the screen's,
/// so that a picture shown at its own size is shown pixel for pixel.
pub(super) fn aligned(rect: Rect, ui: &egui::Ui) -> Rect {
    let scale = ui.ctx().pixels_per_point();
    let from = (rect.min.to_vec2() * scale).round() / scale;
    Rect::from_min_size(from.to_pos2(), rect.size())
}

/// The rectangle made just as big as the picture where it all but is.
pub(super) fn snapped(rect: Rect, picture: Vec2, ui: &egui::Ui) -> Rect {
    let scale = ui.ctx().pixels_per_point();
    let is_near = (rect.size() * scale - picture).abs().max_elem() < 1.5;
    if is_near { Rect::from_min_size(rect.min, picture / scale) } else { rect }
}

/// Whether the edits shown are saved, or have been the same for a moment.
/// Asks for another look once they may have been.
pub(super) fn is_settled(
    library: &Library,
    (entry, recipe): (&Entry, &Develop),
    ui: &egui::Ui,
) -> bool {
    let is_moving = library.retouch.draft.is_some() && *recipe != entry.meta.develop;
    let left = if is_moving { until_rested(recipe, ui) } else { 0.0 };
    if left > 0.0 {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
    left <= 0.0
}

/// How many seconds until these edits have been the same for a moment.
fn until_rested(recipe: &Develop, ui: &egui::Ui) -> f64 {
    let id = egui::Id::unique("edits-since");
    let now = ui.input(|input| input.time);
    let kept: Option<(Develop, f64)> = ui.data(|data| data.get_temp(id));
    let since = kept.filter(|(edits, _)| edits == recipe).map_or(now, |(_, since)| since);
    ui.data_mut(|data| data.insert_temp(id, (recipe.clone(), since)));
    since + REST - now
}

/// How many pixels long a photo of this `size` that fits at `fitted` is
/// drawn when shown at `scale`: as many of the screen's as it takes when it
/// fits, for its pieces are laid over it when it is shown larger, or as many
/// as there may be if it is too large for that.
pub(super) fn across(entry: &Entry, size: Vec2, (scale, fitted): (f32, f32)) -> u32 {
    if entry.facts.shape.is_none() {
        return UNKNOWN_SIDE;
    }
    let own = size.max_elem().max(1.0);
    let (scale, most) =
        if is_too_large(size) { (scale, LARGEST_SIDE) } else { (scale.min(fitted), u32::MAX) };
    u32::saturating_from((own * scale).round().clamp(1.0, own)).min(most)
}

pub(super) fn is_too_large(size: Vec2) -> bool {
    size.x * size.y > MOST_PIXELS
}

#[cfg(test)]
mod tests;
