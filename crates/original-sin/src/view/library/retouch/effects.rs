//! Picasa's effects: sliders for the soft ones, a colour wheel for tints
//! and filters, and a brush for focal black and white.

use eframe::egui::{self, Color32, Sense, Vec2};
use sin_catalog::develop::{Adjust, Develop, Effect, Spot, Tint, hue_colour};

use super::{
    Brush, Dial, Library, Msg, able_row, adjust, brush_button, level, muted, signed, tuned,
};
use crate::app::library::retouch::FOCAL_SIZE;
use sin_cast::SaturatingFrom;

/// The hue a tint starts at: a warm orange.
const WARM: u16 = 30;
/// The filter black and white starts with: orange, as on a camera.
const ORANGE: u16 = 30;

const fn effect(change: Effect) -> Adjust {
    Adjust::Effect(change)
}

pub(super) fn show(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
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
    let turned = |h| Effect::Tint(Tint::new(h, strength));
    picked.extend(wheel(ui, tint.is_some(), ("Tint colour", hue), turned));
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
    let hue = filter.unwrap_or(ORANGE);
    picked.extend(wheel(ui, filter.is_some(), ("Filter colour", hue), |h| Effect::Filter(Some(h))));
    picked
}

/// A hue slider with a swatch of the colour chosen, dim while it colours
/// nothing.
fn wheel(
    ui: &mut egui::Ui,
    on: bool,
    (label, hue): (&str, u16),
    make: impl Fn(u16) -> Effect,
) -> Vec<Msg> {
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().slider_width -= 20.0;
        let (swatch, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        ui.painter().rect_filled(swatch, 3.0, swatch_colour(hue));
        let dial = Dial::new(label, f64::from(hue), 0.0..=359.0).resting(f64::from(WARM));
        tuned(ui, dial, |v| effect(make(degrees(v))))
    };
    ui.add_enabled_ui(on, |ui| ui.horizontal(row).inner).inner
}

fn degrees(hue: f64) -> u16 {
    u16::saturating_from(hue.round().clamp(0.0, 359.0))
}

fn swatch_colour(hue: u16) -> Color32 {
    let [r, g, b] = hue_colour(hue).map(|c| level(c * 255.0));
    Color32::from_rgb(r, g, b)
}

fn focal(library: &Library, focal: Option<Spot>, ui: &mut egui::Ui) -> Vec<Msg> {
    let hover = "Keep one part in colour; click it on the photo";
    let pick = ("\u{1f3af} Focal black & white\u{2026}", hover, Brush::Focal);
    let mut picked: Vec<Msg> = brush_button(library, pick, ui).into_iter().collect();
    ui.label(muted("Click the part of the photo to keep in colour."));
    let [x, y, radius] = focal.map_or([0.0, 0.0, FOCAL_SIZE], Spot::parts);
    let dial = Dial::new("Focal size", radius * 100.0, 5.0..=100.0).resting(FOCAL_SIZE * 100.0);
    let sized = |v: f64| effect(Effect::Focal(Spot::new(x, y, v / 100.0)));
    picked.extend(ui.add_enabled_ui(focal.is_some(), |ui| tuned(ui, dial, sized)).inner);
    let remove = adjust(effect(Effect::Focal(None)));
    picked.extend(able_row(ui, [("Remove focal", focal.is_some(), remove)]));
    picked
}
