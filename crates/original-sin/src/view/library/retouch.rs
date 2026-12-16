//! The edit panel beside the viewer, laid out like Picasa's: basic fixes
//! first, then light, colour and detail, with colour by hue, the lens
//! corrections, the curve and the effects tucked away below. Sliders show their effect while they move and save
//! when let go; nothing is written into the photo.

mod curve;
mod effects;
mod local;
mod presets;
mod tools;

use std::ops::RangeInclusive;

use eframe::egui::{self, Button, CollapsingHeader, ComboBox, RichText, ScrollArea, Slider};
use sin_catalog::develop::{Adjust, Develop, Finish, MOST_TILT};

use super::muted;
use crate::app::Msg;
use crate::app::library::retouch::{self as edit, Aspect, Brush};
use crate::app::library::{Library, viewer};

fn send(msg: edit::Msg) -> Msg {
    msg.into()
}

fn adjust(change: Adjust) -> Msg {
    send(edit::Msg::Adjust(change))
}

/// The Info and Edit tabs at the top of the viewer's side panel.
pub(super) fn tabs(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let open = library.retouch.open;
    ui.horizontal(|ui| {
        let info = ui.selectable_label(!open, "Info").clicked() && open;
        let edit = ui.selectable_label(open, "Edit").on_hover_text("E").clicked() && !open;
        ui.separator();
        (info || edit).then(|| send(edit::Msg::Panel(!open)))
    })
    .inner
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(entry) = library.current().and_then(|at| library.catalog.get(at)) else {
        return Vec::new();
    };
    if entry.is_video() {
        ui.label(muted("Videos are not edited here."));
        return Vec::new();
    }
    let recipe = library.retouch.draft.clone().unwrap_or_else(|| entry.meta.develop.clone());
    let mut picked = Vec::new();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        picked.extend(basics(library, &recipe, ui));
        picked.extend(light(&recipe, ui));
        picked.extend(colour(library, &recipe, ui));
        picked.extend(detail(&recipe, ui));
        picked.extend(curve::show(&recipe, ui));
        picked.extend(local::show(library, &recipe, ui));
        picked.extend(effects::show(library, &recipe, ui));
        picked.extend(footer(library, &recipe, ui));
    });
    picked
}

fn section(
    title: &str,
    ui: &mut egui::Ui,
    body: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    folding(title, true, ui, body)
}

/// A section that starts folded away.
fn tucked(
    title: &str,
    ui: &mut egui::Ui,
    body: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    folding(title, false, ui, body)
}

fn folding(
    title: &str,
    open: bool,
    ui: &mut egui::Ui,
    body: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    CollapsingHeader::new(RichText::new(title).strong())
        .default_open(open)
        .show(ui, body)
        .body_returned
        .unwrap_or_default()
}

fn basics(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    section("Basic fixes", ui, |ui| {
        let mut picked = match library.retouch.brush {
            Some(Brush::Crop) => cropping(library, ui),
            Some(Brush::RedEye) => red_eye(library, recipe, ui),
            Some(brush @ (Brush::Heal | Brush::Clone)) => mending(library, recipe, brush, ui),
            Some(Brush::Focal | Brush::Radial | Brush::Graduated | Brush::Neutral) | None => {
                brushes(recipe, ui)
            }
        };
        picked.extend(straighten(recipe, ui));
        picked.extend(automatic(recipe, ui));
        picked
    })
}

fn brushes(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal_wrapped(|ui| {
        let crop = ui.button("\u{2702} Crop\u{2026}").on_hover_text("Drag a box on the photo");
        let eyes = ui
            .button("\u{1f441} Red-eye\u{2026}")
            .on_hover_text("Fixes the red eyes it finds; click any others");
        let heal =
            ui.button("\u{271a} Heal\u{2026}").on_hover_text("Click each blemish to hide it");
        let clone =
            ui.button("\u{2398} Clone\u{2026}").on_hover_text("Cover a spot with another part");
        let mut picked = Vec::new();
        let chosen = [(crop, Brush::Crop), (eyes, Brush::RedEye), (heal, Brush::Heal)];
        for (button, brush) in chosen.into_iter().chain([(clone, Brush::Clone)]) {
            picked.extend(button.clicked().then(|| send(edit::Msg::Brush(Some(brush)))));
        }
        if recipe.crop.is_some() && ui.button("Remove crop").clicked() {
            picked.push(adjust(Adjust::Crop(None)));
        }
        picked
    })
    .inner
}

fn cropping(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted("Drag on the photo: inside moves the box, edges resize it."));
    let mut picked = Vec::new();
    ComboBox::new("crop-aspect", "Shape").selected_text(library.retouch.aspect.name()).show_ui(
        ui,
        |ui| {
            for aspect in Aspect::ALL {
                if ui.selectable_label(library.retouch.aspect == aspect, aspect.name()).clicked() {
                    picked.push(send(edit::Msg::Aspect(aspect)));
                }
            }
        },
    );
    ui.horizontal(|ui| {
        picked.extend(ui.button("Apply crop").clicked().then(|| send(edit::Msg::ApplyCrop)));
        picked.extend(ui.button("Cancel").clicked().then(|| send(edit::Msg::Brush(None))));
    });
    picked
}

fn red_eye(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted("Red eyes found are fixed at once. Click the centre of any other red pupil."));
    let mut size = library.retouch.spot;
    let mut picked = Vec::new();
    if ui.add(Slider::new(&mut size, 1..=10).text("Size")).changed() {
        picked.push(send(edit::Msg::SpotSize(size)));
    }
    ui.horizontal_wrapped(|ui| {
        let find = ui.button("Find red eyes").on_hover_text("Look for red pupils again");
        picked.extend(find.clicked().then(|| send(edit::Msg::FindRedEyes)));
        let fixes = recipe.red_eye.len();
        let clear = ui.add_enabled(fixes > 0, Button::new(format!("Undo all ({fixes})")));
        picked.extend(clear.clicked().then(|| adjust(Adjust::ClearRedEye)));
        picked.extend(ui.button("Done").clicked().then(|| send(edit::Msg::Brush(None))));
    });
    picked
}

fn mending(library: &Library, recipe: &Develop, brush: Brush, ui: &mut egui::Ui) -> Vec<Msg> {
    let hint = match (brush, library.retouch.source) {
        (Brush::Heal, _) => "Click each blemish; the best match nearby covers it.",
        (_, None) => "Click the part of the photo to copy from.",
        (_, Some(_)) => "Now click the spot to cover with it.",
    };
    ui.label(muted(hint));
    let mut size = library.retouch.spot;
    let mut picked = Vec::new();
    if ui.add(Slider::new(&mut size, 1..=10).text("Size")).changed() {
        picked.push(send(edit::Msg::SpotSize(size)));
    }
    ui.horizontal_wrapped(|ui| {
        let made = recipe.patches.len();
        let last = ui.add_enabled(made > 0, Button::new("Undo last"));
        picked.extend(last.clicked().then(|| adjust(Adjust::UndoPatch)));
        let all = ui.add_enabled(made > 0, Button::new(format!("Undo all patches ({made})")));
        picked.extend(all.clicked().then(|| adjust(Adjust::ClearPatches)));
        picked.extend(ui.button("Done").clicked().then(|| send(edit::Msg::Brush(None))));
    });
    picked
}

fn straighten(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let limit = f64::from(MOST_TILT) / 10.0;
    let dial = Dial::new("Straighten \u{b0}", recipe.tilt_degrees(), -limit..=limit).step(0.1);
    tuned(ui, dial, |degrees| Adjust::Straighten(tenths(degrees)))
}

#[expect(clippy::cast_possible_truncation, reason = "clamped to the tilt range first")]
fn tenths(degrees: f64) -> i16 {
    let limit = f64::from(MOST_TILT);
    (degrees * 10.0).round().clamp(-limit, limit) as i16
}

fn automatic(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    let lucky =
        ui.button("\u{2728} I'm feeling lucky").on_hover_text("Automatic contrast and colour");
    picked.extend(lucky.clicked().then(|| adjust(Adjust::Lucky)));
    ui.horizontal_wrapped(|ui| {
        let (mut contrast, mut colour) = (recipe.auto_contrast, recipe.auto_colour);
        if ui.checkbox(&mut contrast, "Auto contrast").changed() {
            picked.push(adjust(Adjust::AutoContrast(contrast)));
        }
        if ui.checkbox(&mut colour, "Auto colour").changed() {
            picked.push(adjust(Adjust::AutoColour(colour)));
        }
    });
    picked
}

fn light(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    section("Light", ui, |ui| {
        let mut picked = amount(ui, "Exposure", recipe.exposure, Adjust::Exposure);
        picked.extend(amount(ui, "Contrast", recipe.contrast, Adjust::Contrast));
        picked.extend(amount(ui, "Shadows", recipe.shadows, Adjust::Shadows));
        picked.extend(amount(ui, "Midtones", recipe.midtones, Adjust::Midtones));
        picked.extend(amount(ui, "Highlights", recipe.highlights, Adjust::Highlights));
        picked.extend(levels(recipe, ui));
        picked
    })
}

fn levels(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let (black, white) = (recipe.black, recipe.white);
    let dark = Dial::new("Black point", f64::from(black), 0.0..=254.0);
    let mut picked =
        tuned(ui, dark, |value| Adjust::Levels(level(value).min(white.saturating_sub(1)), white));
    let light = Dial::new("White point", f64::from(white), 1.0..=255.0).resting(255.0);
    picked.extend(tuned(ui, light, |value| {
        Adjust::Levels(black, level(value).max(black.saturating_add(1)))
    }));
    picked
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped first")]
const fn level(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn colour(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    section("Colour", ui, |ui| {
        let mut picked = tools::white_balance(library, recipe, ui);
        picked.extend(amount(ui, "Saturation", recipe.saturation, Adjust::Saturation));
        picked.extend(amount(ui, "Warmth", recipe.warmth, Adjust::Warmth));
        ui.horizontal_wrapped(|ui| {
            for finish in Finish::ALL {
                if ui.radio(recipe.finish == finish, finish.name()).clicked() {
                    picked.push(adjust(Adjust::Finish(finish)));
                }
            }
        });
        picked.extend(tools::hues(recipe, ui));
        picked
    })
}

/// Detail, and below it the lens corrections tucked away.
fn detail(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = section("Detail", ui, |ui| {
        let dial = Dial::new("Sharpen", f64::from(recipe.sharpen), 0.0..=100.0);
        let mut picked = tuned(ui, dial, |value| Adjust::Sharpen(level(value).min(100)));
        picked.extend(tools::finer(recipe, ui));
        picked
    });
    picked.extend(tools::lens(recipe, ui));
    picked
}

fn footer(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = presets::show(library, recipe, ui);
    ui.separator();
    let button = ui.add_enabled(!recipe.is_untouched(), Button::new("Hold to see the original"));
    let pressed = button.is_pointer_button_down_on();
    if pressed != library.retouch.original {
        picked.push(send(edit::Msg::Original(pressed)));
    }
    picked.extend(moving(library, recipe, ui));
    picked.extend(copies(library, ui));
    ui.label(muted("Edits live in the sidecar; the photo file never changes.").small());
    if let Some(card) = &library.card {
        ui.label(muted(format!("Drawn on {card} when that is faster.")).small());
    }
    picked
}

/// Copying edits to paste on other photos, or dropping them all.
fn moving(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.horizontal_wrapped(|ui| {
        let copy = ui.add_enabled(!recipe.is_untouched(), Button::new("Copy edits"));
        picked.extend(copy.clicked().then(|| send(edit::Msg::Copy)));
        let paste = ui.add_enabled(library.retouch.copied.is_some(), Button::new("Paste edits"));
        picked.extend(paste.clicked().then(|| send(edit::Msg::Paste)));
        let reset = ui.add_enabled(!recipe.is_untouched(), Button::new("Reset all"));
        picked.extend(reset.clicked().then(|| adjust(Adjust::All(Develop::default()))));
    });
    picked
}

/// Another set of edits for the same file, or taking this one away.
fn copies(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    use crate::app::library::organise::Msg as Organise;
    ui.horizontal_wrapped(|ui| {
        let make = ui.button("Make virtual copy").on_hover_text("Ctrl+'");
        let mut picked: Vec<Msg> =
            make.clicked().then(|| Organise::VirtualCopy.into()).into_iter().collect();
        let viewed = library.current().and_then(|at| library.catalog.get(at));
        if viewed.is_some_and(sin_catalog::Entry::is_copy)
            && ui.button("Remove this copy\u{2026}").clicked()
        {
            picked.push(Organise::Trash.into());
        }
        picked
    })
    .inner
}

/// A -100 to 100 slider.
fn amount(ui: &mut egui::Ui, label: &str, value: i8, make: fn(i8) -> Adjust) -> Vec<Msg> {
    tuned(ui, Dial::new(label, f64::from(value), -100.0..=100.0), |value| make(signed(value)))
}

#[expect(clippy::cast_possible_truncation, reason = "clamped to the slider range first")]
const fn signed(value: f64) -> i8 {
    value.round().clamp(-100.0, 100.0) as i8
}

/// What a slider shows: its value, range, step and where it rests.
struct Dial<'a> {
    label: &'a str,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    rest: f64,
}

impl<'a> Dial<'a> {
    const fn new(label: &'a str, value: f64, range: RangeInclusive<f64>) -> Self {
        let rest = 0.0_f64.clamp(*range.start(), *range.end());
        Self { label, value, range, step: 1.0, rest }
    }

    const fn step(self, step: f64) -> Self {
        Self { step, ..self }
    }

    const fn resting(self, rest: f64) -> Self {
        Self { rest, ..self }
    }
}

/// A slider that previews while dragged and saves once let go. A double
/// click puts it back to rest.
fn tuned(ui: &mut egui::Ui, dial: Dial<'_>, make: impl Fn(f64) -> Adjust) -> Vec<Msg> {
    let mut moved = dial.value;
    let decimals = usize::from(dial.step < 1.0);
    let slider = Slider::new(&mut moved, dial.range)
        .step_by(dial.step)
        .fixed_decimals(decimals)
        .text(dial.label);
    let response = ui.add(slider);
    let mut picked = Vec::new();
    if response.double_clicked() {
        return vec![adjust(make(dial.rest))];
    }
    if response.changed() {
        picked.push(send(edit::Msg::Preview(make(moved))));
    }
    if response.drag_stopped() || (response.changed() && !response.dragged()) {
        picked.push(adjust(make(moved)));
    }
    picked
}

/// The edit panel from the grid: open the photo with the panel showing.
pub(super) fn open_editor(at: usize) -> [Msg; 2] {
    [viewer::Msg::Open(at).into(), send(edit::Msg::Panel(true))]
}
