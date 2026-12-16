//! The finer tools of the edit panel: white balance picked from the photo,
//! colour by hue, noise reduction, clarity and dehazing, and the lens and
//! perspective corrections.

use eframe::egui::{self, CollapsingHeader};
use sin_catalog::develop::{Adjust, BANDS, Develop, Optic, Part};

use super::{Dial, adjust, amount, level, send, signed, tucked, tuned};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::retouch::{self as edit, Brush};
use crate::view::library::muted;

/// A button to pick the white balance from the photo, and one to undo it.
pub(super) fn white_balance(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let picking = library.retouch.brush == Some(Brush::Neutral);
    let mut picked = Vec::new();
    ui.horizontal_wrapped(|ui| {
        let pick = ui
            .selectable_label(picking, "Pick white balance\u{2026}")
            .on_hover_text("Click a part of the photo that should be grey or white");
        let brush = (!picking).then_some(Brush::Neutral);
        picked.extend(pick.clicked().then(|| send(edit::Msg::Brush(brush))));
        if recipe.neutral.is_some() && ui.button("Reset white balance").clicked() {
            picked.push(adjust(Adjust::Neutral(None)));
        }
    });
    if picking {
        ui.label(muted("Click a part that should be grey or white."));
    }
    picked
}

/// Each band of hues turned, made stronger or weaker, and lightened or
/// darkened on its own.
pub(super) fn hues(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    tucked("Colour by hue", ui, |ui| {
        let parts = [
            (Part::Hue, "Hue shift"),
            (Part::Saturation, "Saturation by hue"),
            (Part::Lightness, "Lightness by hue"),
        ];
        let mut picked = Vec::new();
        for (part, title) in parts {
            let body = CollapsingHeader::new(title)
                .id_salt(("hue-part", title))
                .show(ui, |ui| bands(recipe, part, ui));
            picked.extend(body.body_returned.unwrap_or_default());
        }
        if !recipe.bands.is_none() && ui.button("Reset colour by hue").clicked() {
            picked.push(adjust(Adjust::ClearBands));
        }
        picked
    })
}

/// One slider a band for one part of the colour.
fn bands(recipe: &Develop, part: Part, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    for (band, (name, _)) in BANDS.iter().enumerate() {
        let dial = Dial::new(name, f64::from(recipe.bands.get(band, part)), -100.0..=100.0);
        picked.extend(tuned(ui, dial, |value| Adjust::Band(band, part, signed(value))));
    }
    picked
}

/// Noise reduction, clarity and dehazing.
pub(super) fn finer(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let noise = Dial::new("Noise reduction", f64::from(recipe.noise), 0.0..=100.0);
    let mut picked = tuned(ui, noise, |value| Adjust::Noise(level(value).min(100)));
    picked.extend(amount(ui, "Clarity", recipe.clarity, Adjust::Clarity));
    picked.extend(amount(ui, "Dehaze", recipe.dehaze, Adjust::Dehaze));
    picked
}

/// Makes one lens or perspective correction of an amount.
type Correction = fn(i8) -> Optic;

/// A button to correct the chosen photos as their lenses were measured,
/// and one to take a photo's profile off.
fn profile(profiled: bool, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.horizontal_wrapped(|ui| {
        let find = ui.button("Use lens profile").on_hover_text(
            "Correct distortion, colour fringes and dark corners as measured for the lens. \
                Uses the lens profiles darktable, RawTherapee or lensfun install.",
        );
        picked.extend(find.clicked().then(|| send(edit::Msg::FindLensProfiles)));
        if profiled && ui.button("Remove profile").clicked() {
            picked.push(adjust(Adjust::Optic(Optic::Profile(None))));
        }
    });
    if profiled {
        ui.label(muted("The lens's profile is applied; the dials below add to it."));
    }
    picked
}

/// The corrections for the lens and for a camera tilted up, down or
/// sideways.
pub(super) fn lens(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    tucked("Lens and perspective", ui, |ui| {
        let optics = &recipe.optics;
        let dials: [(&str, i8, Correction); 6] = [
            ("Distortion", optics.distortion, Optic::Distortion),
            ("Upright", optics.vertical, Optic::Vertical),
            ("Sideways", optics.horizontal, Optic::Horizontal),
            ("Vignetting", optics.vignetting, Optic::Vignetting),
            ("Red fringe", optics.red_fringe, Optic::RedFringe),
            ("Blue fringe", optics.blue_fringe, Optic::BlueFringe),
        ];
        let mut picked = profile(optics.profile.is_some(), ui);
        ui.label(muted(
            "Distortion straightens bowed lines; upright and sideways square a tilted camera.",
        ));
        for (label, value, optic) in dials {
            let dial = Dial::new(label, f64::from(value), -100.0..=100.0);
            picked.extend(tuned(ui, dial, |value| Adjust::Optic(optic(signed(value)))));
        }
        picked
    })
}
