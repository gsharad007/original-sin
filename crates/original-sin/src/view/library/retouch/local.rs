//! Local adjustments: brushes to draw a radial or graduated area on the
//! photo, a list of those drawn, and sliders for the one chosen.

use eframe::egui::{self, Button};
use sin_catalog::develop::{Adjust, Area, Develop, Local};

use super::{Dial, adjust, send, signed, tucked, tuned};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::retouch::{self as edit, Brush};
use crate::view::library::muted;

pub(super) fn show(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    tucked("Local adjustments", ui, |ui| {
        let mut picked = brushes(library, ui);
        picked.extend(list(library, recipe, ui));
        let chosen = library.retouch.chosen.and_then(|at| Some((at, *recipe.local.get(at)?)));
        if let Some((at, local)) = chosen {
            picked.extend(sliders(at, local, ui));
        }
        picked
    })
}

fn brushes(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let hint = match library.retouch.brush {
        Some(Brush::Radial) => "Drag from the middle of the part outwards.",
        Some(Brush::Graduated) => "Drag from where it is strongest to where it ends.",
        _ => return choices(ui),
    };
    ui.label(muted(hint));
    ui.button("Done").clicked().then(|| send(edit::Msg::Brush(None))).into_iter().collect()
}

/// The buttons that take up the radial or graduated brush.
fn choices(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal_wrapped(|ui| {
        let radial =
            ui.button("\u{25ce} Radial\u{2026}").on_hover_text("Change a round part of the photo");
        let graduated = ui
            .button("\u{1f313} Graduated\u{2026}")
            .on_hover_text("Fade a change across the photo");
        [(radial, Brush::Radial), (graduated, Brush::Graduated)]
            .into_iter()
            .filter(|(button, _)| button.clicked())
            .map(|(_, brush)| send(edit::Msg::Brush(Some(brush))))
            .collect()
    })
    .inner
}

fn list(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.horizontal_wrapped(|ui| {
        for (at, local) in recipe.local.iter().enumerate() {
            let kind = match local.area {
                Area::Radial { .. } => "Radial",
                Area::Graduated { .. } => "Graduated",
            };
            let chosen = library.retouch.chosen == Some(at);
            if ui.selectable_label(chosen, format!("{kind} {}", at + 1)).clicked() {
                picked.push(send(edit::Msg::Choose((!chosen).then_some(at))));
            }
        }
    });
    picked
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
    if let Area::Radial { spot, outside } = local.area {
        let mut flipped = outside;
        if ui.checkbox(&mut flipped, "Work outside the circle").changed() {
            let area = Area::Radial { spot, outside: flipped };
            picked.push(adjust(set(Local { area, ..local })));
        }
    }
    if ui.add(Button::new("Remove this adjustment")).clicked() {
        picked.extend([send(edit::Msg::Choose(None)), adjust(Adjust::RemoveLocal(at))]);
    }
    picked
}
