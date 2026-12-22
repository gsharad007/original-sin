//! The edit panel beside the viewer: a tab for each kind of edit, and below
//! them what is done with all the edits at once. Every tool has its place
//! and is dim while there is nothing for it to do. Sliders show their
//! effect while they move and save when let go; nothing is written into
//! the photo.

mod curve;
mod effects;
mod hands;
mod local;
mod presets;
mod tools;

use std::ops::RangeInclusive;

use eframe::egui::{self, Button, Slider};
use sin_catalog::develop::{Adjust, Develop, Finish, MOST_TILT};

use super::fixed::{line, pane, tabs};
use super::muted;
use crate::app::Msg;
use crate::app::library::retouch::{self as edit, Brush};
use crate::app::library::{Kit, Library, looks, viewer};
use sin_cast::SaturatingFrom;

/// The height kept for what is done with all the edits at once.
const FOOT: f32 = 84.0;

fn send(msg: edit::Msg) -> Msg {
    msg.into()
}

fn adjust(change: Adjust) -> Msg {
    send(edit::Msg::Adjust(change))
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(entry) = library.current().and_then(|at| library.catalog.get(at)) else {
        return Vec::new();
    };
    let video = entry.is_video();
    let recipe = library.retouch.draft.clone().unwrap_or_else(|| entry.meta.develop.clone());
    let says = if video { "Videos are not edited here." } else { "The photo file never changes." };
    line(ui, ui.available_width(), muted(says));
    ui.add_enabled_ui(!video, |ui| panel(library, &recipe, ui)).inner
}

fn panel(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let kit = library.looks.kit;
    let all = Kit::ALL.iter().map(|&tab| (tab, tab.name(), true));
    let tab = ui.scope(|ui| tabs(ui, 3, all, kit)).inner;
    let mut picked: Vec<Msg> = tab.map(|tab| looks::Msg::Kit(tab).into()).into_iter().collect();
    let edits = pane(kit.name()).max_height((ui.available_height() - FOOT).max(60.0));
    picked.extend(edits.show(ui, |ui| edited(library, recipe, ui)).inner);
    picked.extend(footer(library, recipe, ui));
    picked
}

/// The edits of the tab open.
fn edited(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    match library.looks.kit {
        Kit::Fix => basics(library, recipe, ui),
        Kit::Colour => colour(library, recipe, ui),
        Kit::Hues => tools::hues(recipe, ui),
        Kit::Detail => detail(recipe, ui),
        Kit::Lens => tools::lens(recipe, ui),
        Kit::Curve => curve::show(recipe, ui),
        Kit::Areas => local::show(library, recipe, ui),
        Kit::Effects => effects::show(library, recipe, ui),
        Kit::Presets => presets::show(library, recipe, ui),
    }
}

fn basics(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = hands::show(library, recipe, ui);
    picked.extend(straighten(recipe, ui));
    picked.extend(automatic(recipe, ui));
    ui.separator();
    picked.extend(light(recipe, ui));
    picked
}

/// A button that takes up a brush, lit while it is in hand, and puts it
/// down again.
fn brush_button(
    library: &Library,
    (label, hover, brush): (&str, &str, Brush),
    ui: &mut egui::Ui,
) -> Option<Msg> {
    let held = library.retouch.brush == Some(brush);
    let button = Button::selectable(held, label).frame_when_inactive(true);
    let clicked = ui.add(button).on_hover_text(hover).clicked();
    clicked.then(|| send(edit::Msg::Brush((!held).then_some(brush))))
}

fn straighten(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let limit = f64::from(MOST_TILT) / 10.0;
    let dial = Dial::new("Straighten \u{b0}", recipe.tilt_degrees(), -limit..=limit).step(0.1);
    tuned(ui, dial, |degrees| Adjust::Straighten(tenths(degrees)))
}

fn tenths(degrees: f64) -> i16 {
    let limit = f64::from(MOST_TILT);
    i16::saturating_from((degrees * 10.0).round().clamp(-limit, limit))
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
    let mut picked = amount(ui, "Exposure", recipe.exposure, Adjust::Exposure);
    picked.extend(amount(ui, "Contrast", recipe.contrast, Adjust::Contrast));
    picked.extend(amount(ui, "Shadows", recipe.shadows, Adjust::Shadows));
    picked.extend(amount(ui, "Midtones", recipe.midtones, Adjust::Midtones));
    picked.extend(amount(ui, "Highlights", recipe.highlights, Adjust::Highlights));
    picked.extend(levels(recipe, ui));
    picked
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

fn level(value: f64) -> u8 {
    u8::saturating_from(value.round().clamp(0.0, 255.0))
}

fn colour(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = tools::white_balance(library, recipe, ui);
    picked.extend(amount(ui, "Saturation", recipe.saturation, Adjust::Saturation));
    picked.extend(amount(ui, "Warmth", recipe.warmth, Adjust::Warmth));
    let finish = |finish: &Finish| ui.radio(recipe.finish == *finish, finish.name()).clicked();
    picked.extend(Finish::ALL.into_iter().filter(finish).map(|f| adjust(Adjust::Finish(f))));
    picked
}

fn detail(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let dial = Dial::new("Sharpen", f64::from(recipe.sharpen), 0.0..=100.0);
    let mut picked = tuned(ui, dial, |value| Adjust::Sharpen(level(value).min(100)));
    picked.extend(tools::finer(recipe, ui));
    picked
}

/// What is done with all the edits at once, whatever tab is open.
fn footer(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.separator();
    let mut picked = Vec::new();
    let button = ui.add_enabled(!recipe.is_untouched(), Button::new("Hold to see the original"));
    let pressed = button.is_pointer_button_down_on();
    if let Some(card) = &library.card {
        button.on_hover_text(format!("Drawn on {card} when that is faster."));
    }
    if pressed != library.retouch.original {
        picked.push(send(edit::Msg::Original(pressed)));
    }
    picked.extend(moving(library, recipe, ui));
    picked.extend(copies(library, ui));
    picked
}

/// Copying edits to paste on other photos, or dropping them all.
fn moving(library: &Library, recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    let edited = !recipe.is_untouched();
    let buttons = [
        ("Copy edits", edited, edit::Msg::Copy),
        ("Paste edits", library.retouch.copied.is_some(), edit::Msg::Paste),
        ("Reset all", edited, edit::Msg::Adjust(Adjust::All(Develop::default()))),
    ];
    able_row(ui, buttons.map(|(label, able, msg)| (label, able, send(msg))))
}

/// Another set of edits for the same file, or taking this one away.
fn copies(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    use crate::app::library::organise::Msg as Organise;
    let viewed = library.current().and_then(|at| library.catalog.get(at));
    let copy = viewed.is_some_and(sin_catalog::Entry::is_copy);
    let make = ("Make virtual copy", true, Organise::VirtualCopy.into());
    able_row(ui, [make, ("Remove copy\u{2026}", copy, Organise::Trash.into())])
}

/// A row of buttons, each dim while it has nothing to do, and what the
/// clicked ones send.
fn able_row<'a>(
    ui: &mut egui::Ui,
    row: impl IntoIterator<Item = (&'a str, bool, Msg)>,
) -> Vec<Msg> {
    let shown = |ui: &mut egui::Ui| {
        let clicked = row
            .into_iter()
            .filter(|(label, able, _)| ui.add_enabled(*able, Button::new(*label)).clicked());
        clicked.map(|(.., msg)| msg).collect()
    };
    ui.horizontal_wrapped(shown).inner
}

/// A -100 to 100 slider.
fn amount(ui: &mut egui::Ui, label: &str, value: i8, make: fn(i8) -> Adjust) -> Vec<Msg> {
    tuned(ui, Dial::new(label, f64::from(value), -100.0..=100.0), |value| make(signed(value)))
}

fn signed(value: f64) -> i8 {
    i8::saturating_from(value.round().clamp(-100.0, 100.0))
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
