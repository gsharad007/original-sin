//! Picasa's effects: sliders for the soft ones, a colour wheel for tints
//! and filters, and a brush for focal black and white.

use eframe::egui::{self, Color32, Sense, Vec2};
use sin_catalog::develop::{Adjust, Develop, Effect, Spot, Tint, hue_colour};

use super::{Dial, adjust, level, send, signed, tucked, tuned};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::retouch::{self as edit, Brush, FOCAL_SIZE};
use crate::view::library::muted;

/// The hue a tint starts at: a warm orange.
const WARM: u16 = 30;
/// The filter black and white starts with: orange, as on a camera.
const ORANGE: u16 = 30;

const fn effect(change: Effect) -> Adjust {
    Adjust::Effect(change)
}

pub(super) fn show(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    tucked("Effects", ui, |ui| {
        let effects = recipe.effects;
        let vignette = Dial::new("Vignette", f64::from(effects.vignette), -100.0..=100.0);
        let mut picked = tuned(ui, vignette, |v| effect(Effect::Vignette(signed(v))));
        picked.extend(strength(ui, "Glow", effects.glow, Effect::Glow));
        picked.extend(strength(ui, "Soft focus", effects.soft_focus, Effect::SoftFocus));
        picked.extend(strength(ui, "Film grain", effects.grain, Effect::Grain));
        ui.separator();
        picked.extend(tint(effects.tint, ui));
        picked.extend(filter(effects.filter, ui));
        ui.separator();
        picked.extend(focal(library, effects.focal, ui));
        picked
    })
}

/// A 0 to 100 slider.
fn strength(ui: &mut egui::Ui, label: &str, value: u8, make: fn(u8) -> Effect) -> Vec<Msg> {
    let dial = Dial::new(label, f64::from(value), 0.0..=100.0);
    tuned(ui, dial, |v| effect(make(level(v).min(100))))
}

fn tint(tint: Option<Tint>, ui: &mut egui::Ui) -> Vec<Msg> {
    let hue = tint.map_or(WARM, Tint::hue);
    let strength = tint.map_or(0, Tint::strength);
    let dial = Dial::new("Tint", f64::from(strength), 0.0..=100.0);
    let mut picked = tuned(ui, dial, |v| effect(Effect::Tint(Tint::new(hue, level(v).min(100)))));
    if tint.is_some() {
        picked.extend(wheel(ui, "Tint colour", hue, |h| Effect::Tint(Tint::new(h, strength))));
    }
    picked
}

fn filter(filter: Option<u16>, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut on = filter.is_some();
    let mut picked = Vec::new();
    let check = ui.checkbox(&mut on, "Filtered black & white");
    let check = check.on_hover_text("Black and white as through a coloured filter");
    if check.changed() {
        picked.push(adjust(effect(Effect::Filter(on.then_some(ORANGE)))));
    }
    if let Some(hue) = filter {
        picked.extend(wheel(ui, "Filter colour", hue, |h| Effect::Filter(Some(h))));
    }
    picked
}

/// A hue slider with a swatch of the colour chosen.
fn wheel(ui: &mut egui::Ui, label: &str, hue: u16, make: impl Fn(u16) -> Effect) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let (swatch, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        ui.painter().rect_filled(swatch, 3.0, swatch_colour(hue));
        let dial = Dial::new(label, f64::from(hue), 0.0..=359.0).resting(f64::from(WARM));
        tuned(ui, dial, |v| effect(make(degrees(v))))
    })
    .inner
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped first")]
const fn degrees(hue: f64) -> u16 {
    hue.round().clamp(0.0, 359.0) as u16
}

fn swatch_colour(hue: u16) -> Color32 {
    let [r, g, b] = hue_colour(hue).map(|c| level(c * 255.0));
    Color32::from_rgb(r, g, b)
}

fn focal(library: &Library, focal: Option<Spot>, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    if library.retouch.brush == Some(Brush::Focal) {
        ui.label(muted("Click the part of the photo to keep in colour."));
        picked.extend(ui.button("Done").clicked().then(|| send(edit::Msg::Brush(None))));
    } else {
        ui.horizontal_wrapped(|ui| {
            let pick = ui.button("\u{1f3af} Focal black & white\u{2026}");
            let pick = pick.on_hover_text("Keep one part in colour; click it on the photo");
            picked.extend(pick.clicked().then(|| send(edit::Msg::Brush(Some(Brush::Focal)))));
            if focal.is_some() && ui.button("Remove").clicked() {
                picked.push(adjust(effect(Effect::Focal(None))));
            }
        });
    }
    if let Some(spot) = focal {
        let [x, y, radius] = spot.parts();
        let dial = Dial::new("Focal size", radius * 100.0, 5.0..=100.0).resting(FOCAL_SIZE * 100.0);
        picked.extend(tuned(ui, dial, |v| effect(Effect::Focal(Spot::new(x, y, v / 100.0)))));
    }
    picked
}
