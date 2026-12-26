//! The tools worked by hand on the photo: cropping, red eyes, healing and
//! cloning. What the one in hand offers has a space of its own below them.

use eframe::egui::{self, ComboBox, Slider};
use sin_catalog::develop::{Adjust, Develop};

use super::{Brush, Library, Msg, able_row, adjust, brush_button, edit, muted, send};
use crate::app::library::retouch::Aspect;
use crate::view::library::fixed::slot;

/// Room for a hint of two lines, a slider and two rows of buttons.
const OPTIONS: f32 = 112.0;

const BRUSHES: [(&str, &str, Brush); 4] = [
    ("\u{2702} Crop\u{2026}", "Drag a box on the photo", Brush::Crop),
    ("\u{1f441} Red-eye\u{2026}", "Fixes the red eyes it finds; click any others", Brush::RedEye),
    ("\u{271a} Heal\u{2026}", "Click each blemish to hide it", Brush::Heal),
    ("\u{2398} Clone\u{2026}", "Cover a spot with another part", Brush::Clone),
];

pub(super) fn show(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let row = |ui: &mut egui::Ui| {
        let brushes = BRUSHES.into_iter();
        brushes.filter_map(|brush| brush_button(library, brush, ui)).collect::<Vec<_>>()
    };
    let mut picked = ui.horizontal_wrapped(row).inner;
    picked.extend(slot(ui, ("in-hand", OPTIONS), |ui| in_hand(library, recipe, ui)));
    picked
}

/// What the tool in hand offers, or taking the crop off when none is.
fn in_hand(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    match library.retouch.brush {
        Some(Brush::Crop) => cropping(library, ui),
        Some(Brush::RedEye) => red_eye(library, recipe, ui),
        Some(brush @ (Brush::Heal | Brush::Clone)) => mending(library, recipe, brush, ui),
        Some(Brush::Focal | Brush::Radial | Brush::Graduated | Brush::Neutral) | None => {
            ui.label(muted("Take up a tool, then work on the photo."));
            able_row(ui, [("Remove crop", recipe.crop.is_some(), adjust(Adjust::Crop(None)))])
        }
    }
}

fn cropping(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted("Drag on the photo: inside moves the box, edges resize it."));
    let aspect = library.retouch.aspect;
    let shapes = ComboBox::new("crop-aspect", "Shape").selected_text(aspect.name());
    let shown = shapes.show_ui(ui, |ui| {
        let shape = |shape: &Aspect| ui.selectable_label(aspect == *shape, shape.name()).clicked();
        Aspect::ALL.into_iter().filter(shape).last()
    });
    let shape = shown.inner.flatten().map(|shape| send(edit::Msg::Aspect(shape)));
    let ends = [("Apply crop", edit::Msg::ApplyCrop), ("Cancel", edit::Msg::Brush(None))];
    let ended = able_row(ui, ends.map(|(label, msg)| (label, true, send(msg))));
    shape.into_iter().chain(ended).collect()
}

/// What to do with a spot brush, and a slider for its size.
fn spot_size(library: &Library, hint: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted(hint));
    let mut size = library.retouch.spot;
    let sized = ui.add(Slider::new(&mut size, 1..=10).text("Size")).changed();
    sized.then(|| send(edit::Msg::SpotSize(size))).into_iter().collect()
}

const DONE: (&str, bool, edit::Msg) = ("Done", true, edit::Msg::Brush(None));

fn red_eye(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let hint = "Those found are fixed at once. Click the centre of any other red pupil.";
    let mut picked = spot_size(library, hint, ui);
    let fixes = recipe.red_eye.len();
    let undo = format!("Undo all ({fixes})");
    let buttons = [
        ("Find red eyes", true, edit::Msg::FindRedEyes),
        (undo.as_str(), fixes > 0, edit::Msg::Adjust(Adjust::ClearRedEye)),
        DONE,
    ];
    picked.extend(able_row(ui, buttons.map(|(label, able, msg)| (label, able, send(msg)))));
    picked
}

fn mending(library: &Library, recipe: &Develop, brush: Brush, ui: &mut egui::Ui) -> Vec<Msg> {
    let hint = match (brush, library.retouch.source) {
        (Brush::Heal, _) => "Click each blemish; the best match nearby covers it.",
        (_, None) => "Click the part of the photo to copy from.",
        (_, Some(_)) => "Now click the spot to cover with it.",
    };
    let mut picked = spot_size(library, hint, ui);
    let made = recipe.patches.len();
    let undo = format!("Undo all patches ({made})");
    let buttons = [
        ("Undo last", made > 0, edit::Msg::Adjust(Adjust::UndoPatch)),
        (undo.as_str(), made > 0, edit::Msg::Adjust(Adjust::ClearPatches)),
        DONE,
    ];
    picked.extend(able_row(ui, buttons.map(|(label, able, msg)| (label, able, send(msg)))));
    picked
}
