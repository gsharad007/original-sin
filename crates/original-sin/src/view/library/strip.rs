//! Going from photo to photo in the viewer: the strip of neighbours below
//! it and the arrows at its sides.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_catalog::Entry;

use super::picture;
use super::tile::Scene;
use crate::app::Msg;
use crate::app::library::{Library, viewer};
use crate::gallery::{Gallery, Key};
use crate::theme;

/// A neighbour's width in the strip, and the space around it.
const FRAME: f32 = 58.0;
const SPACE: f32 = 4.0;
/// How far from the sides the pointer brings up the arrows.
const REACH: f32 = 90.0;

/// An arrow at each side while the pointer is near it, to step by.
pub(super) fn arrows(library: &Library, at: usize, (area, ui): (Rect, &egui::Ui)) -> Option<Msg> {
    let here = library.shown_for(at);
    let previous = (area.left_center() + Vec2::new(34.0, 0.0), "\u{25c0}", "Previous photo", -1);
    let next = (area.right_center() - Vec2::new(34.0, 0.0), "\u{25b6}", "Next photo", 1);
    let there = |steps| library.neighbour(here, steps).is_some_and(|next| next != here);
    let mut sides = [previous, next].into_iter().filter(|&(.., steps)| there(steps));
    let clicked = sides.find(|&(at, sign, name, _)| arrow((at, sign), name, ui));
    clicked.map(|(.., steps)| viewer::Msg::Step(steps).into())
}

/// Draws an arrow if the pointer is near; whether it was clicked.
fn arrow((centre, sign): (Pos2, &str), name: &str, ui: &egui::Ui) -> bool {
    let space = Rect::from_center_size(centre, Vec2::splat(44.0));
    let button = ui.interact(space, ui.scope_id().with(name), Sense::click());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if is_near(centre, ui) {
        disc((centre, sign), if button.hovered() { 200 } else { 110 }, ui);
    }
    button.clicked()
}

fn disc((centre, sign): (Pos2, &str), shade: u8, ui: &egui::Ui) {
    ui.painter().circle_filled(centre, 22.0, Color32::from_black_alpha(shade));
    let font = FontId::proportional(18.0);
    ui.painter().text(centre, Align2::CENTER_CENTER, sign, font, Color32::WHITE);
}

fn is_near(centre: Pos2, ui: &egui::Ui) -> bool {
    let pointer = ui.input(|input| input.pointer.hover_pos());
    pointer.is_some_and(|at| (at.x - centre.x).abs() < REACH && ui.clip_rect().contains(at))
}

/// The photos either side of the one at `at`, to go straight to.
pub(super) fn show(library: &Library, gallery: &Gallery, at: usize, ui: &mut egui::Ui) -> Vec<Msg> {
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), FRAME), Sense::hover());
    let scene = Scene { library, gallery, ui };
    let near = near(library, at, i32::saturating_from(area.width() / 2.0 / (FRAME + SPACE)));
    let place = |steps| {
        let across = f32::nearest_from(steps) * (FRAME + SPACE);
        Rect::from_center_size(area.center() + Vec2::new(across, 0.0), Vec2::splat(FRAME))
    };
    near.into_iter().filter_map(|(steps, at)| scene.frame(at, steps, place(steps))).collect()
}

/// The photos up to so many steps either side of the one at `at`.
fn near(library: &Library, at: usize, either: i32) -> Vec<(i32, usize)> {
    let standing = library.shown_for(at);
    let Some(here) = library.shown.iter().position(|&shown| shown == standing) else {
        return Vec::new();
    };
    let there = |steps| here.checked_add_signed(isize::try_from(steps).ok()?);
    let photo = |steps| Some((steps, *library.shown.get(there(steps)?)?));
    (-either..=either).filter_map(photo).collect()
}

impl Scene<'_> {
    /// One neighbour, dimmed but for the one in view and the one under the
    /// pointer; a click goes to it.
    fn frame(&self, at: usize, steps: i32, space: Rect) -> Option<Msg> {
        let entry = self.library.catalog.get(at)?;
        let id = self.ui.scope_id().with(("frame", at));
        let button = self.ui.interact(space, id, Sense::click()).on_hover_text(entry.name());
        self.neighbour(entry, space);
        self.stress(steps == 0, button.hovered(), space);
        let steps = isize::try_from(steps).ok()?;
        (button.clicked() && steps != 0).then(|| viewer::Msg::Step(steps).into())
    }

    fn stress(&self, here: bool, hovered: bool, space: Rect) {
        let painter = self.ui.painter();
        if here {
            let line = Stroke::new(3.0, theme::ACCENT);
            painter.rect_stroke(space, 2.0, line, egui::StrokeKind::Inside);
        } else if !hovered {
            painter.rect_filled(space, 0.0, Color32::from_black_alpha(110));
        }
    }

    fn neighbour(&self, entry: &Entry, space: Rect) {
        match self.gallery.get(&Key::thumb(entry)) {
            Some(texture) => drop(picture::filling(self.ui, texture, space, entry.meta.rotation)),
            None => picture::placeholder(self.ui, space, ""),
        }
    }
}
