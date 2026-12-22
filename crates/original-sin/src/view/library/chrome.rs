//! The bar above the photo in the viewer.

use std::iter;

use eframe::egui::{self, Align, Layout};
use sin_catalog::{Edit, Entry};

use super::muted;
use crate::app::Msg;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::{self as library, Library, Viewer, Zoom, edit, looks, viewer};
use crate::text;

/// The bar above the picture: sorting through's while it runs, else the
/// viewer's own.
pub(super) fn top_bar(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    match &library.sorting {
        Some(sorting) => super::sorting::bar(library, sorting, ui),
        None => bar(library, view, ui),
    }
}

fn bar(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let back = ui.button("\u{2b05} Back").on_hover_text("Esc").clicked();
        let right = Layout::right_to_left(Align::Center);
        let mut picked = ui.with_layout(right, |ui| buttons(library, view, ui)).inner;
        picked.extend(back.then(|| viewer::Msg::Close.into()));
        picked
    })
    .inner
}

/// The buttons, from the right edge, then where in the photos this one is.
fn buttons(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = panels(library, ui);
    picked.extend(heart(library, view.at, ui));
    picked.extend(looking(library, view, ui));
    picked.extend(stack(library, view.at, ui));
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.add(egui::Label::new(muted(whereabouts(library, view.at))).truncate());
    });
    picked
}

/// "3 of 365   beach.jpg   2023-06-04".
fn whereabouts(library: &Library, at: usize) -> String {
    let standing = library.shown_for(at);
    let position = library.shown.iter().position(|&shown| shown == standing).map_or(0, |p| p + 1);
    let entry = library.catalog.get(at);
    let name = entry.map(Entry::name).unwrap_or_default();
    let date = entry.and_then(Entry::iso_date).unwrap_or_default();
    let total = text::count(library.shown.len());
    format!("{} of {total}   {name}   {date}", text::count(position))
}

/// Editing the photo, or reading about it, in the panel at the right.
fn panels(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let editing = library.retouch.open;
    let edit = ui.selectable_label(editing, "Edit").on_hover_text("E").clicked();
    let reading = library.looks.info && !editing;
    let info = ui.selectable_label(reading, "Info").on_hover_text("I").clicked();
    let panel = (edit || (info && editing)).then(|| Retouch::Panel(!editing).into());
    let turned = info && (!editing || !library.looks.info);
    panel.into_iter().chain(turned.then(|| looks::Msg::Info.into())).collect()
}

fn heart(library: &Library, at: usize, ui: &mut egui::Ui) -> Option<Msg> {
    let loved = library.catalog.get(at)?.meta.favorite;
    let sign = if loved { "\u{2665}" } else { "\u{2661}" };
    let clicked = ui.button(sign).on_hover_text("Favourite (F)").clicked();
    clicked.then(|| edit::Msg::Apply(Edit::Favorite(!loved)).into())
}

/// Ways of looking at the photo.
fn looking(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    let zoom = match view.zoom {
        Zoom::Fit => ("100%", "Z", viewer::Msg::Zoom(Zoom::Scale(1.0))),
        Zoom::Scale(_) => ("Fit", "Z", viewer::Msg::Zoom(Zoom::Fit)),
    };
    let buttons = [("Compare", "C", viewer::Msg::Compare), playing(view, ui), zoom].into_iter();
    let boxes = face_boxes(library, ui);
    let clicked =
        buttons.filter(|(label, keys, _)| ui.button(*label).on_hover_text(*keys).clicked());
    boxes.into_iter().chain(clicked.map(|(_, _, msg)| msg.into())).collect()
}

/// The button that starts the slideshow, or stops it.
fn playing(view: &Viewer, ui: &egui::Ui) -> (&'static str, &'static str, viewer::Msg) {
    let label = if view.slideshow.is_some() { "\u{23f8} Stop" } else { "\u{25b6} Slideshow" };
    let now = ui.input(|input| input.time);
    (label, "Space", viewer::Msg::Slideshow { now, interval: 4.0 })
}

/// Showing or hiding the boxes around faces.
fn face_boxes(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let boxes = ui.selectable_label(library.faces.boxes, "Faces").on_hover_text("N");
    boxes.clicked().then(|| library::faces::Msg::Boxes(!library.faces.boxes).into())
}

/// One button for each file of the photo's stack: the JPEG, the RAW and
/// the Live Photo's video, which plays when chosen.
fn stack(library: &Library, at: usize, ui: &mut egui::Ui) -> Vec<Msg> {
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
