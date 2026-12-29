//! The finer tools of the edit panel: white balance picked from the photo,
//! colour by hue, noise reduction, clarity and dehazing, and the lens and
//! perspective corrections.

use eframe::egui::{self, RichText};
use sin_catalog::develop::{Adjust, BANDS, Develop, Optic, Part};

use super::{
    Brush, Dial, Library, Msg, able_row, adjust, amount, brush_button, edit, level, line, muted,
    send, signed, tuned,
};

/// A button to pick the white balance from the photo, and one to undo it.
pub(super) fn white_balance(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let pick = ("Pick white balance\u{2026}", "Then click the photo", Brush::Neutral);
    let picked = brush_button(library, pick, ui);
    ui.label(muted("Click a part that should be grey or white."));
    let reset = ("Reset white balance", recipe.neutral.is_some(), adjust(Adjust::Neutral(None)));
    picked.into_iter().chain(able_row(ui, [reset])).collect()
}

/// Each band of hues turned, made stronger or weaker, and lightened or
/// darkened on its own.
pub(super) fn hues(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let some = !recipe.bands.is_none();
    let mut picked = able_row(ui, [("Reset hues", some, adjust(Adjust::ClearBands))]);
    for (part, title) in
        [(Part::Hue, "Shift"), (Part::Saturation, "Saturation"), (Part::Lightness, "Lightness")]
    {
        ui.label(RichText::new(title).strong());
        picked.extend(ui.push_id(title, |ui| bands(recipe, part, ui)).inner);
    }
    picked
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
    let what = "Correct distortion, colour fringes and dark corners as measured for the lens. \
                Uses the lens profiles darktable, RawTherapee or lensfun install.";
    let off = adjust(Adjust::Optic(Optic::Profile(None)));
    let buttons = [
        ("Use lens profile", true, send(edit::Msg::FindLensProfiles)),
        ("Remove profile", profiled, off),
    ];
    let picked = able_row(ui, buttons);
    let says = if profiled { "Profile on; the dials add to it." } else { "No profile in use." };
    line(ui, ui.available_width(), muted(says));
    ui.label(muted(what).small());
    picked
}

/// The corrections for the lens and for a camera tilted up, down or
/// sideways.
pub(super) fn lens(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let optics = &recipe.optics;
    let dials: [(&str, i8, Correction); 6] = [
        ("Distortion", optics.distortion, Optic::Distortion),
        ("Upright", optics.vertical, Optic::Vertical),
        ("Sideways", optics.horizontal, Optic::Horizontal),
        ("Vignetting", optics.vignetting, Optic::Vignetting),
        ("Red fringe", optics.red_fringe, Optic::RedFringe),
        ("Blue fringe", optics.blue_fringe, Optic::BlueFringe),
    ];
    let mut picked = Vec::new();
    for (label, value, optic) in dials {
        let dial = Dial::new(label, f64::from(value), -100.0..=100.0);
        picked.extend(tuned(ui, dial, |value| Adjust::Optic(optic(signed(value)))));
    }
    picked.extend(profile(optics.profile.is_some(), ui));
    picked
}
