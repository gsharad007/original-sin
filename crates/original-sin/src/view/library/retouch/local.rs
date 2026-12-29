//! Local adjustments: brushes to draw a radial or graduated area on the
//! photo, a list of those drawn, and sliders for the one chosen.

use eframe::egui::{self, Button};
use sin_catalog::develop::{Adjust, Area, Develop, Local, Spot};

use super::{Brush, Dial, Library, Msg, adjust, brush_button, edit, muted, send, signed, tuned};
use crate::view::library::fixed::slot;

/// Room for two rows of areas drawn.
const LISTED: f32 = 48.0;

pub(super) fn show(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = brushes(library, ui);
    picked.extend(slot(ui, ("areas", LISTED), |ui| list(library, recipe, ui)));
    let chosen = library.retouch.chosen.and_then(|at| Some((at, *recipe.local.get(at)?)));
    // WHY: with none chosen the sliders are dim, but stay where they are
    let shown = chosen.or_else(|| Some((0, Local { exposure: 0, ..Local::new(anywhere()?) })));
    if let Some((at, local)) = shown {
        picked.extend(ui.add_enabled_ui(chosen.is_some(), |ui| sliders(at, local, ui)).inner);
    }
    picked
}

fn anywhere() -> Option<Area> {
    Some(Area::Radial { spot: Spot::new(0.5, 0.5, 0.5)?, outside: false })
}

/// The buttons that take up the radial or graduated brush, and how each is
/// used.
fn brushes(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let brushes = [
        ("\u{25ce} Radial\u{2026}", "Change a round part of the photo", Brush::Radial),
        ("\u{1f313} Graduated\u{2026}", "Fade a change across the photo", Brush::Graduated),
    ];
    let row = |ui: &mut egui::Ui| {
        brushes.into_iter().filter_map(|brush| brush_button(library, brush, ui)).collect()
    };
    let picked = ui.horizontal(row).inner;
    ui.label(muted("Drag from where it is strongest to where it ends."));
    picked
}

/// The areas drawn, to choose one or, clicked again, none.
fn list(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let chosen = library.retouch.chosen;
    let row = |ui: &mut egui::Ui| {
        let areas = recipe.local.iter().enumerate();
        let clicked = areas.filter(|(at, local)| {
            ui.selectable_label(chosen == Some(*at), format!("{} {}", kind(local), at + 1))
                .clicked()
        });
        clicked
            .map(|(at, _)| edit::Msg::Choose((chosen != Some(at)).then_some(at)))
            .map(send)
            .collect()
    };
    ui.horizontal_wrapped(row).inner
}

const fn kind(local: &Local) -> &'static str {
    match local.area {
        Area::Radial { .. } => "Radial",
        Area::Graduated { .. } => "Graduated",
    }
}

fn sliders(at: usize, local: Local, ui: &mut egui::Ui) -> Vec<Msg> {
    let set = move |changed: Local| Adjust::SetLocal(at, changed);
    let dial = |label, value: i8| Dial::new(label, f64::from(value), -100.0..=100.0);
    let light = dial("Area light", local.exposure);
    let mut picked = tuned(ui, light, |v| set(Local { exposure: signed(v), ..local }));
    let colour = dial("Area colour", local.saturation);
    picked.extend(tuned(ui, colour, |v| set(Local { saturation: signed(v), ..local })));
    let warmth = dial("Area warmth", local.warmth);
    picked.extend(tuned(ui, warmth, |v| set(Local { warmth: signed(v), ..local })));
    let round = matches!(local.area, Area::Radial { .. });
    picked.extend(ui.add_enabled_ui(round, |ui| flipped(at, local, ui)).inner);
    if ui.add(Button::new("Remove this adjustment")).clicked() {
        picked.extend([send(edit::Msg::Choose(None)), adjust(Adjust::RemoveLocal(at))]);
    }
    picked
}

/// Whether a round area works inside its circle or outside it.
fn flipped(at: usize, local: Local, ui: &mut egui::Ui) -> Option<Msg> {
    let mut outside = matches!(local.area, Area::Radial { outside: true, .. });
    let changed = ui.checkbox(&mut outside, "Work outside the circle").changed();
    let Area::Radial { spot, .. } = local.area else { return None };
    let area = Area::Radial { spot, outside };
    changed.then(|| adjust(Adjust::SetLocal(at, Local { area, ..local })))
}
