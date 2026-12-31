//! The presets of the edit panel: each kept look given in one click, and
//! the photo's own look kept under a new name.

use eframe::egui::{self, Button, TextEdit};
use sin_catalog::develop::Develop;

use super::{Library, Msg, muted, send};
use crate::app::library::retouch::Msg as Edit;
use crate::view::library::fixed::cross;

pub(super) fn show(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    let mut name = library.retouch.preset_name.clone();
    let typed = ui.add(TextEdit::singleline(&mut name).hint_text("Name for this look"));
    picked.extend(typed.changed().then(|| send(Edit::PresetName(name.clone()))));
    let can = !name.trim().is_empty() && !recipe.look().is_untouched();
    let save = ui.add_enabled(can, Button::new("Save as preset"));
    let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    picked.extend((save.clicked() || (entered && can)).then(|| send(Edit::SavePreset)));
    ui.label(
        muted(
            "A preset keeps every edit but the crop, straightening and fixes placed on the photo.",
        )
        .small(),
    );
    ui.separator();
    picked.extend(kept(library, ui));
    picked
}

/// A button for each preset, to give it, and one to forget it; then one to
/// bring back the last forgotten.
fn kept(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    for (at, preset) in library.retouch.presets.iter().enumerate() {
        ui.horizontal(|ui| {
            let give = ui.button(&preset.name).on_hover_text("Give this look to the photo");
            picked.extend(give.clicked().then(|| send(Edit::ApplyPreset(at))));
            let forget = cross(ui, true, &format!("Forget {}", preset.name));
            picked.extend(forget.then(|| send(Edit::ForgetPreset(at))));
        });
    }
    if library.retouch.presets.is_empty() {
        ui.label(muted("No presets yet."));
    }
    picked.extend(forgotten(library, ui));
    picked
}

/// The way back for the preset forgotten last.
fn forgotten(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let (_, gone) = library.retouch.forgotten.last()?;
    let back = ui.button(format!("Bring back \u{201c}{}\u{201d}", gone.name));
    back.clicked().then(|| send(Edit::BringBackPreset))
}
