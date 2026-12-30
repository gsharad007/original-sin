//! The info panel: facts about the photo and the fields to describe it,
//! each on a line of its own that stays put from photo to photo. With
//! several photos chosen, changes go to all of them.

use eframe::egui::{self, RichText, TextEdit};
use sin_catalog::{Edit, Entry, Tag};

use super::fixed::{line, pane, slot, tabs};
use super::{about, field_at, muted, thrown};
use crate::app::Msg;
use crate::app::library::{About, Field, Library, Tool, edit, looks, tools};
use crate::{text, theme};

/// The heights of the spaces that hold as much as there is to say.
const CAPTION: f32 = 40.0;
const TAGS: f32 = 48.0;
const CHIPS: f32 = 26.0;

pub(super) fn apply(change: Edit) -> Msg {
    edit::Msg::Apply(change).into()
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let current = library.current();
    let Some((at, entry)) = current.and_then(|at| Some((at, library.catalog.get(at)?))) else {
        ui.label(muted("Choose a photo to see and change its details."));
        return Vec::new();
    };
    let mut picked: Vec<Msg> = facts(library, (at, entry), ui).into_iter().collect();
    ui.separator();
    picked.extend(words(library, entry, ui));
    ui.separator();
    let all = About::ALL.iter().map(|&tab| (tab, tab.name(), true));
    let tab = ui.scope(|ui| tabs(ui, 4, all, library.looks.about)).inner;
    picked.extend(tab.map(|tab| looks::Msg::About(tab).into()));
    let foot = pane(library.looks.about.name());
    picked.extend(foot.show(ui, |ui| about::show(library, (at, entry), ui)).inner);
    picked
}

/// The photo's name; or, with several chosen, how many are changed by what
/// is typed below.
fn name(library: &Library, entry: &Entry) -> RichText {
    let chosen = library.selected.len();
    if library.viewer.is_some() || chosen < 2 {
        return RichText::new(entry.name()).strong();
    }
    let all = format!("{} chosen: changes go to all", text::count(chosen));
    RichText::new(all).strong().color(theme::ACCENT)
}

/// Five lines: name, time, size, place and folder. One thrown away says so
/// in place of its place.
fn facts(library: &Library, (at, entry): (usize, &Entry), ui: &mut egui::Ui) -> Option<Msg> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let width = ui.available_width();
    line(ui, width, name(library, entry));
    line(ui, width, muted(when(entry)));
    line(ui, width, muted(size_line(entry)));
    let whereabouts_said = thrown::said(library, at, entry).unwrap_or_else(|| whereabouts(entry));
    line(ui, width, muted(whereabouts_said));
    let link = folder(entry, ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    link
}

/// The folder the photo is in, which opens where it is kept.
fn folder(entry: &Entry, ui: &mut egui::Ui) -> Option<Msg> {
    let name = entry.folder().display().to_string();
    let name = if name.is_empty() { "Show in folder" } else { &name };
    let link = egui::Label::new(muted(name).small().underline()).truncate();
    let link = ui.add(link.sense(egui::Sense::click())).on_hover_text("Show in folder");
    link.clicked().then(|| tools::Msg::Run(Tool::ShowInFolder).into())
}

/// The photo's width and height and its camera, if known, and how many
/// bytes it holds.
fn size_line(entry: &Entry) -> String {
    let shape = entry.facts.shape.map(|d| format!("{} \u{d7} {}", d.width(), d.height()));
    let camera = entry.camera_name().map(str::to_owned);
    let parts = [shape, Some(text::human_bytes(entry.facts.bytes)), camera];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ")
}

fn whereabouts(entry: &Entry) -> String {
    let Some(place) = entry.place() else { return "No place".to_owned() };
    let named = entry.place_name.as_ref().map(|name| format!("{} \u{b7} ", name.label()));
    let at = format!("{:.4}, {:.4}", place.latitude(), place.longitude());
    format!("{}{at}", named.unwrap_or_default())
}

fn when(entry: &Entry) -> String {
    let Some(date) = entry.when_text() else { return "No date".to_owned() };
    if entry.roughly().is_some() {
        return date;
    }
    let Some(local) = entry.local() else { return format!("{date}, going by the file") };
    let day = local.unix().rem_euclid(86_400);
    format!("{date}  {:02}:{:02}", day / 3600, day % 3600 / 60)
}

fn words(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = slot(ui, ("caption", CAPTION), |ui| caption(library, ui));
    picked.extend(written(library, ui, (Field::Tag, "Add tags: beach, Places/France")));
    let tag = |tag: &Tag| (tag.to_string(), apply(Edit::RemoveTag(tag.clone())));
    let tags = entry.meta.tags.iter().map(tag);
    picked.extend(slot(ui, ("tags", TAGS), |ui| chips(ui, "Remove", tags)));
    let hint = if library.faces.picked.is_some() { "Name the face picked" } else { "Add a person" };
    picked.extend(written(library, ui, (Field::Person, hint)));
    let person = |name: &str| (aged(library, entry, name), apply(Edit::RemovePerson(name.into())));
    let people = entry.meta.people.iter().map(|face| person(&face.name));
    picked.extend(slot(ui, ("people", CHIPS), |ui| chips(ui, "Remove", people)));
    picked.extend(albums(library, entry, ui));
    picked
}

/// Someone's name, and how old they are on the photo if that is known.
fn aged(library: &Library, entry: &Entry, name: &str) -> String {
    let age = entry.days().and_then(|days| library.catalog.albums.age(name, days));
    age.map_or_else(|| name.to_owned(), |age| format!("{name} ({age})"))
}

/// Where a field of the panel is known by.
fn place(field: Field) -> egui::Id {
    egui::Id::unique(("info", field))
}

/// Gives the field the keyboard when that was asked for.
fn asked(library: &Library, field: Field, typed: &egui::Response) -> Option<Msg> {
    let asked = library.looks.field == Some(field);
    if asked {
        typed.request_focus();
    }
    asked.then(|| looks::Msg::Writing.into())
}

/// A field that a key goes to.
fn written(library: &Library, ui: &mut egui::Ui, (field, hint): (Field, &str)) -> Vec<Msg> {
    let (mut picked, typed) = field_at(library, ui, (field, place(field), hint));
    picked.extend(asked(library, field, &typed));
    picked
}

const FILLS: &str = "{people}, {place}, {date}, {camera} and {name} fill in each photo's own, \
    and {caption} the caption it has.";

fn caption(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut text = library.draft(Field::Caption).to_owned();
    let field = TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY);
    let typed = ui.add(field.id(place(Field::Caption)).hint_text("Add a caption"));
    let typed = typed.on_hover_text(FILLS);
    let written = asked(library, Field::Caption, &typed);
    let draft = typed.changed().then(|| edit::Msg::Draft(Field::Caption, text).into());
    let commit = typed.lost_focus().then(|| edit::Msg::Commit(Field::Caption).into());
    draft.into_iter().chain(commit).chain(written).collect()
}

fn albums(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = written(library, ui, (Field::Album, "Put in an album"));
    let albums = library.catalog.albums.albums_of(entry.path()).into_iter();
    let leave = |name: &str| (name.to_owned(), edit::Msg::LeaveAlbum(name.to_owned()).into());
    picked.extend(slot(ui, ("albums", CHIPS), |ui| chips(ui, "Remove", albums.map(leave))));
    picked
}

/// Chips, each with a cross that does what `hover` says.
pub(super) fn chips(
    ui: &mut egui::Ui,
    hover: &str,
    chips: impl Iterator<Item = (String, Msg)>,
) -> Vec<Msg> {
    ui.horizontal_wrapped(|ui| {
        let clicked = |(name, _): &(String, Msg)| {
            ui.button(format!("{name}  \u{2716}")).on_hover_text(hover).clicked()
        };
        chips.filter(clicked).map(|(_, remove)| remove).collect()
    })
    .inner
}
