//! What the row over a photo in the viewer offers.

use std::iter;

use eframe::egui;
use sin_catalog::Entry;

use crate::app::Msg;
use crate::app::library::{self as library, Library, Viewer, Zoom, viewer};
use crate::text;
use crate::view::keys;

/// Said after a photo's name while its file cannot be read.
const AWAY: &str = "   (its disk is not plugged in)";

/// "3 of 365   beach.jpg   2023-06-04".
pub(super) fn whereabouts(library: &Library, at: usize) -> String {
    let standing = library.shown_for(at);
    let position = library.shown.iter().position(|&shown| shown == standing).map_or(0, |p| p + 1);
    let entry = library.catalog.get(at);
    let (name, date) = (entry.map(Entry::name), entry.and_then(Entry::when_text));
    let (name, date) = (name.unwrap_or_default(), date.unwrap_or_default());
    let away = entry.filter(|entry| library.is_away(entry.path())).map_or("", |_| AWAY);
    let total = text::count(library.shown.len());
    format!("{} of {total}   {name}   {date}{away}", text::count(position))
}

/// Ways of looking at the photo, each lit while it is on.
pub(super) fn looking(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    let now = ui.input(|input| input.time);
    let zoom = if view.zoom == Zoom::Fit { Zoom::Scale(1.0) } else { Zoom::Fit };
    let buttons = [
        ("Compare", "photo.compare", !view.compare.is_empty(), viewer::Msg::Compare),
        (
            PLAY,
            "photo.slideshow",
            view.slideshow.is_some(),
            viewer::Msg::Slideshow { now, interval: 4.0 },
        ),
        ("100%", "zoom.full", view.zoom != Zoom::Fit, viewer::Msg::Zoom(zoom)),
    ];
    let boxes = face_boxes(library, ui);
    let clicked = buttons.into_iter().filter(|(label, id, on, _)| {
        let key = keys::key_of(ui, id);
        ui.selectable_label(*on, *label).on_hover_text(key).clicked()
    });
    boxes.into_iter().chain(clicked.map(|(.., msg)| msg.into())).collect()
}

const PLAY: &str = "\u{25b6} Slideshow";

/// Showing or hiding the boxes around faces.
fn face_boxes(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let boxes = ui.selectable_label(library.faces.boxes, "Faces");
    let boxes = boxes.on_hover_text(keys::key_of(ui, "photo.faces"));
    boxes.clicked().then(|| library::faces::Msg::Boxes(!library.faces.boxes).into())
}

/// One button for each file of the photo's stack: the JPEG, the RAW and
/// the Live Photo's video, which plays when chosen.
pub(super) fn stack(library: &Library, at: usize, ui: &mut egui::Ui) -> Vec<Msg> {
    let members = library.catalog.stacks().members(at);
    if members.len() < 2 || library.separate_pairs {
        return Vec::new();
    }
    let there = |member| Some((member, library.catalog.get(member)?));
    let mut members = members.into_iter().filter_map(there);
    let clicked = members.find(|&(member, entry)| partner(entry, member == at, ui));
    let Some((member, entry)) = clicked else { return Vec::new() };
    let play = is_live(entry).then(|| library::video::Msg::Play(0.0).into());
    iter::once(viewer::Msg::Partner(member).into()).chain(play).collect()
}

fn is_live(entry: &Entry) -> bool {
    sin_catalog::stacks::part(entry) == Some(sin_catalog::Part::Live)
}

/// The button of one file of a stack; whether it asks for another one.
fn partner(entry: &Entry, here: bool, ui: &mut egui::Ui) -> bool {
    let label = if is_live(entry) { "Live".to_owned() } else { extension(entry) };
    let hover = format!("Show {}", entry.name());
    ui.selectable_label(here, label).on_hover_text(hover).clicked() && !here
}

fn extension(entry: &Entry) -> String {
    let extension = entry.path().extension().map(|e| e.to_string_lossy().to_uppercase());
    match extension.as_deref() {
        Some("JPG") => "JPEG".to_owned(),
        other => other.unwrap_or_default().to_owned(),
    }
}
