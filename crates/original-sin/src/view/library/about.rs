//! The foot of the info panel: what was found in the photo, its camera,
//! its place, and who made it, one of them at a time.

use eframe::egui::{self, Button};
use sin_catalog::{Edit, Entry};

use super::fixed::cross;
use super::info::{apply, chips};
use super::{details, field, muted};
use crate::app::Msg;
use crate::app::library::{About, Field, Library, codes, edit, rights, things, tools};

pub(super) fn show(library: &Library, (at, entry): (usize, &Entry), ui: &mut egui::Ui) -> Vec<Msg> {
    match library.looks.about {
        About::Found => found(library, (at, entry), ui),
        About::Camera => details::show(library, at, entry, ui),
        About::Place => place(library, entry, ui),
        About::Rights => owner(library, ui),
    }
}

/// What models on this computer say of the photo, and what is kept with it.
fn found(library: &Library, (at, entry): (usize, &Entry), ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = field(library, ui, Field::Note, "Note, which copies do not carry (Enter)");
    picked.extend(shows(entry, ui));
    if !entry.writing.is_empty() {
        ui.label(muted(format!("Reads {}", entry.writing.join(" "))))
            .on_hover_text("Read by a model on this computer. Search with text:word.");
    }
    flaws(entry, ui);
    stacked(library, at, ui);
    if entry.things.is_empty() && entry.writing.is_empty() {
        ui.label(muted("Tools \u{203a} Find looks for what photos show and say."));
    }
    picked
}

/// What a model says the photo shows, each word with a cross that takes it
/// off when the model got it wrong.
fn shows(entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    if entry.things.is_empty() {
        return Vec::new();
    }
    ui.label(muted("Shows"))
        .on_hover_text("Named by a model on this computer. Search for any of these words.");
    let words = entry.things.iter();
    let words = words.map(|word| (word.clone(), things::Msg::Forget(word.clone()).into()));
    chips(ui, "Not in this photo: take this word off", words)
}

/// What judging found wrong with the photo, if anything.
fn flaws(entry: &Entry, ui: &mut egui::Ui) {
    let Some(quality) = entry.quality else { return };
    let blurry = quality.is_blurry().then(|| "Looks blurry".to_owned());
    let shut = quality.has_closed_eyes().then(|| match quality.eyes_closed {
        1 => "Someone's eyes look shut".to_owned(),
        shut => format!("{shut} people's eyes look shut"),
    });
    let found: Vec<String> = [blurry, shut].into_iter().flatten().collect();
    if !found.is_empty() {
        ui.label(muted(found.join(" \u{b7} ")))
            .on_hover_text("Judged on this computer. Search with is:blurry or is:blinking.");
    }
}

/// The other files of the photo's stack, which its stars, tags and
/// moves also reach.
fn stacked(library: &Library, at: usize, ui: &mut egui::Ui) {
    if library.separate_pairs {
        return;
    }
    let members = library.catalog.stacks().members(at);
    let others = members.iter().filter(|&&member| member != at);
    let names: Vec<String> =
        others.filter_map(|&member| library.catalog.get(member).map(Entry::name)).collect();
    if !names.is_empty() {
        ui.label(muted(format!("Stacked with {}", names.join(", "))))
            .on_hover_text("Stars, tags, places and moves apply to every file of the stack.");
    }
}

/// Typing where the photo was taken, clearing it, or finding it on a track.
fn place(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    // WHY: two full-width fields in one row would push the panel wider every frame
    ui.columns_const(|[left, right]| {
        picked.extend(field(library, left, Field::Latitude, "Latitude"));
        picked.extend(field(library, right, Field::Longitude, "Longitude"));
    });
    ui.horizontal(|ui| {
        let set = ui.button("Set place").clicked();
        picked.extend(set.then(|| edit::Msg::Commit(Field::Latitude).into()));
        let clear = ui.add_enabled(entry.meta.place.is_some(), Button::new("Clear place"));
        picked.extend(clear.clicked().then(|| apply(Edit::Place(None))));
    });
    ui.separator();
    picked.extend(ui.add_enabled_ui(library.track.is_some(), |ui| track(library, ui)).inner);
    picked
}

/// Placing photos by the track loaded from the Tools menu.
fn track(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted("Camera clock ahead of UTC, in hours")).on_hover_text(
        "Such as 2 for Paris in summer; blank for the photos' own time or the history's. \
            Tools \u{203a} Find loads a track.",
    );
    let mut picked = field(library, ui, Field::Clock, "auto");
    picked.extend(ui.button("Geotag from track").clicked().then(|| tools::Msg::ApplyTrack.into()));
    picked
}

/// Who made the photo and who owns it, typed or from a saved template,
/// which may give a caption and keywords too.
fn owner(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = field(library, ui, Field::Creator, "Who took it (Enter to set)");
    picked.extend(field(library, ui, Field::Copyright, "\u{a9} Your Name (Enter to set)"));
    picked.extend(from_templates(library, ui));
    picked
}

/// Details saved by name, and saving some.
fn from_templates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted("Templates")).on_hover_text(TEMPLATES);
    let mut picked = ui.horizontal_wrapped(|ui| templates(library, ui)).inner;
    picked.extend(field(library, ui, Field::Wording, "Caption: {people} in {place}, {date}"));
    picked.extend(field(library, ui, Field::Keywords, "Tags: wedding, Places/France"));
    picked.extend(field(library, ui, Field::RightsName, "Save these four as\u{2026} (Enter)"));
    let codes = ui.button("Short codes\u{2026}").on_hover_text(CODES).clicked();
    picked.extend(codes.then(|| codes::Msg::Ask.into()));
    picked
}

const TEMPLATES: &str = "Each sets the creator, copyright, caption and tags saved under its name \
    on the chosen photos; what was left empty stays as it is.";
const CODES: &str = "For what you type often: =ak= can stand for Ada King.";

/// A button for each saved template, with a cross that forgets it.
fn templates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let kept = library.templates.iter();
    kept.flat_map(|template| self::template(template, ui)).collect()
}

fn template(template: &rights::Template, ui: &mut egui::Ui) -> impl Iterator<Item = Msg> + use<> {
    let given = ui.button(&template.name).on_hover_text(template.summary()).clicked();
    let forget = cross(ui, true, &format!("Forget {}", template.name));
    let given = given.then(|| rights::Msg::Use(template.name.clone()).into());
    let forgotten = forget.then(|| rights::Msg::Forget(template.name.clone()).into());
    given.into_iter().chain(forgotten)
}
