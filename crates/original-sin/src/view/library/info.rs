//! The info panel: facts about the photo and everything the user can say
//! about it. With several photos chosen, changes go to all of them.

use eframe::egui::{self, Button, RichText, ScrollArea, TextEdit};
use sin_catalog::{Edit, Entry, Flag, Label, Rating, Rotation, Tag};

use super::{badges, chosen, field, muted};
use crate::app::Msg;
use crate::app::library::{Field, Library, Tool, edit, rights, things, tools};
use crate::text;

fn apply(change: Edit) -> Msg {
    edit::Msg::Apply(change).into()
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let current = library.current();
    let Some((at, entry)) = current.and_then(|at| Some((at, library.catalog.get(at)?))) else {
        ui.label(muted("Choose a photo to see and change its details."));
        return Vec::new();
    };
    let mut picked = Vec::new();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        picked.extend(facts(library, entry, ui));
        stacked(library, at, ui);
        picked.extend(judgement(entry, ui));
        picked.extend(words(library, entry, ui));
        picked.extend(albums(library, entry, ui));
        ui.separator();
        picked.extend(place(library, entry, ui));
        picked.extend(super::details::show(library, at, entry, ui));
        picked.extend(owner(library, ui));
    });
    picked
}

fn facts(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(RichText::new(entry.name()).strong());
    let chosen = library.targets().len();
    if chosen > 1 {
        ui.label(
            RichText::new(format!("{chosen} photos chosen: changes apply to all"))
                .color(crate::theme::ACCENT),
        );
    }
    ui.label(muted(when(entry)));
    ui.label(muted(size_line(entry)));
    let mut picked = shows(entry, ui);
    picked.extend(folder(entry, ui));
    picked
}

/// The folder the photo is in, which opens where it is kept.
fn folder(entry: &Entry, ui: &mut egui::Ui) -> Option<Msg> {
    let name = entry.folder().display().to_string();
    let name = if name.is_empty() { "Show in folder" } else { &name };
    let link = ui.link(muted(name).small()).on_hover_text("Show in folder");
    link.clicked().then(|| tools::Msg::Run(Tool::ShowInFolder).into())
}

/// The photo's width and height and its camera, if known, and how many
/// bytes it holds.
fn size_line(entry: &Entry) -> String {
    let shape = entry.facts.shape.map(|d| format!("{} \u{d7} {}", d.width(), d.height()));
    let camera = entry.camera().map(str::to_owned);
    let parts = [shape, Some(text::human_bytes(entry.facts.bytes)), camera];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ")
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

/// What a model on this computer says the photo shows, each word with a
/// cross that takes it off when the model got it wrong.
fn shows(entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let picked = if entry.things.is_empty() {
        Vec::new()
    } else {
        ui.label(muted("Shows"))
            .on_hover_text("Named by a model on this computer. Search for any of these words.");
        let words = entry.things.iter().map(String::as_str);
        let hover = "Not in this photo: take this word off";
        chips(ui, (words, hover), |word| Some(things::Msg::Forget(word.to_owned()).into()))
    };
    if !entry.writing.is_empty() {
        ui.label(muted(format!("Reads {}", entry.writing.join(" "))))
            .on_hover_text("Read by a model on this computer. Search with text:word.");
    }
    flaws(entry, ui);
    picked
}

/// What judging found wrong with the photo, if anything.
fn flaws(entry: &Entry, ui: &mut egui::Ui) {
    let Some(quality) = entry.quality else { return };
    let mut found = Vec::new();
    if quality.is_blurry() {
        found.push("Looks blurry".to_owned());
    }
    if quality.has_closed_eyes() {
        found.push(match quality.eyes_closed {
            1 => "Someone's eyes look shut".to_owned(),
            shut => format!("{shut} people's eyes look shut"),
        });
    }
    if !found.is_empty() {
        ui.label(muted(found.join(" \u{b7} ")))
            .on_hover_text("Judged on this computer. Search with is:blurry or is:blinking.");
    }
}

fn when(entry: &Entry) -> String {
    let Some(date) = entry.iso_date() else { return "No date".to_owned() };
    let Some(local) = entry.local() else { return format!("{date}, going by the file") };
    let day = local.unix().rem_euclid(86_400);
    format!("{date}  {:02}:{:02}", day / 3600, day % 3600 / 60)
}

/// A button with a tooltip that applies `change` when clicked.
fn hinted(ui: &mut egui::Ui, label: &str, hint: &str, change: Edit) -> Option<Msg> {
    ui.button(label).on_hover_text(hint).clicked().then(|| apply(change))
}

fn judgement(entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let meta = &entry.meta;
    ui.separator();
    let mut picked = ui
        .horizontal(|ui| {
            let mut picked = stars(meta.rating, ui);
            let heart = if meta.favorite { "\u{2665}" } else { "\u{2661}" };
            picked.extend(hinted(ui, heart, "Favourite (F)", Edit::Favorite(!meta.favorite)));
            picked
        })
        .inner;
    picked.extend(flags(meta.flag, ui));
    picked.extend(labels(meta.label, ui));
    picked
}

/// One to five stars; clicking the lit top star clears the rating.
pub(super) fn stars(rating: Rating, ui: &mut egui::Ui) -> Vec<Msg> {
    (1..=Rating::MAX)
        .filter(|&stars| {
            let lit = rating.stars() >= stars;
            ui.add(Button::new(if lit { "\u{2605}" } else { "\u{2606}" }).frame(false))
                .on_hover_text(format!("{stars} stars"))
                .clicked()
        })
        .filter_map(|stars| Rating::new(if rating.stars() == stars { 0 } else { stars }))
        .map(|r| apply(Edit::Rate(r)))
        .collect()
}

fn flags(flag: Flag, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let choices = [
            ("\u{2691} Pick", "P, or U for neither", Flag::Picked),
            ("\u{2716} Reject", "X, or U for neither", Flag::Rejected),
        ];
        let mut picked: Vec<Msg> = choices
            .into_iter()
            .filter(|(label, hover, f)| {
                ui.selectable_label(flag == *f, *label).on_hover_text(*hover).clicked()
            })
            .map(|(_, _, f)| apply(Edit::Flag(if flag == f { Flag::Unflagged } else { f })))
            .collect();
        let turns = [("\u{27f2}", "Turn left (L)", 3), ("\u{27f3}", "Turn right (R)", 1)];
        for (glyph, hint, quarters) in turns {
            let turn = Edit::Rotate(Rotation::quarter_turns(quarters));
            picked.extend(hinted(ui, glyph, hint, turn));
        }
        picked
    })
    .inner
}

fn labels(current: Option<Label>, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        Label::ALL
            .into_iter()
            .filter(|&label| {
                let mark = if current == Some(label) { "\u{2b1b}" } else { "\u{25a0}" };
                let text = RichText::new(mark).color(badges::label_color(label)).size(18.0);
                ui.add(Button::new(text).frame(false)).on_hover_text(label.name()).clicked()
            })
            .map(|label| apply(Edit::Label((current != Some(label)).then_some(label))))
            .collect()
    })
    .inner
}

fn words(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = caption(library, ui);
    picked.extend(removable(ui, entry.meta.tags.iter().map(Tag::as_str), |tag| {
        Tag::parse(tag).map(|t| apply(Edit::RemoveTag(t)))
    }));
    picked.extend(field(library, ui, Field::Tag, "Add tags: beach, Places/France"));
    let names = entry.meta.people.iter().map(|face| face.name.as_str());
    picked.extend(removable(ui, names, |name| Some(apply(Edit::RemovePerson(name.to_owned())))));
    let hint = if library.faces.picked.is_some() { "Name the face picked" } else { "Add a person" };
    picked.extend(field(library, ui, Field::Person, hint));
    picked
}

fn caption(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.separator();
    let mut text = library.draft(Field::Caption).to_owned();
    let typed = ui.add(
        TextEdit::multiline(&mut text)
            .desired_rows(1)
            .desired_width(f32::INFINITY)
            .hint_text("Add a caption"),
    );
    let mut picked: Vec<Msg> = typed
        .changed()
        .then(|| edit::Msg::Draft(Field::Caption, text).into())
        .into_iter()
        .collect();
    picked.extend(typed.lost_focus().then(|| edit::Msg::Commit(Field::Caption).into()));
    picked
}

/// Who made the photo and who owns it, typed or from a saved template.
fn owner(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let header = egui::CollapsingHeader::new("Creator and copyright");
    header.show(ui, |ui| owner_fields(library, ui)).body_returned.unwrap_or_default()
}

fn owner_fields(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = field(library, ui, Field::Creator, "Who took it (Enter to set)");
    picked.extend(field(library, ui, Field::Copyright, "\u{a9} Your Name (Enter to set)"));
    picked.extend(ui.horizontal_wrapped(|ui| templates(library, ui)).inner);
    picked.extend(field(library, ui, Field::RightsName, "Save these two as\u{2026} (Enter)"));
    picked
}

/// A button for each saved template, with a cross that forgets it.
fn templates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked: Vec<Msg> = Vec::new();
    for template in &library.templates {
        let says = format!("Set {} \u{b7} {}", template.creator, template.copyright);
        if ui.button(&template.name).on_hover_text(says).clicked() {
            picked.push(rights::Msg::Use(template.name.clone()).into());
        }
        let forget = ui.small_button("\u{2716}").on_hover_text("Forget this template");
        let label = format!("Forget {}", template.name);
        forget.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if forget.clicked() {
            picked.push(rights::Msg::Forget(template.name.clone()).into());
        }
    }
    picked
}

/// A row of chips, each with a cross that removes it.
fn removable<'a>(
    ui: &mut egui::Ui,
    names: impl Iterator<Item = &'a str>,
    remove: impl Fn(&str) -> Option<Msg>,
) -> Vec<Msg> {
    chips(ui, (names, "Remove"), remove)
}

/// A row of chips, each with a cross that does what `hover` says; nothing
/// at all, not even its space, when there are none.
fn chips<'a>(
    ui: &mut egui::Ui,
    (names, hover): (impl Iterator<Item = &'a str>, &str),
    remove: impl Fn(&str) -> Option<Msg>,
) -> Vec<Msg> {
    let mut names = names.peekable();
    if names.peek().is_none() {
        return Vec::new();
    }
    ui.horizontal_wrapped(|ui| {
        names
            .filter(|name| ui.button(format!("{name}  \u{2716}")).on_hover_text(hover).clicked())
            .filter_map(&remove)
            .collect()
    })
    .inner
}

fn place(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    if let Some(place) = entry.place() {
        let named = entry.place_name.as_ref().map(|name| format!("{} \u{b7} ", name.label()));
        let at = format!("{:.4}, {:.4}", place.latitude(), place.longitude());
        ui.label(muted(format!("{}{at}", named.unwrap_or_default())));
    }
    if entry.meta.place.is_some() {
        picked.extend(ui.button("Clear place").clicked().then(|| apply(Edit::Place(None))));
    }
    let typing = egui::CollapsingHeader::new("Type coordinates");
    picked.extend(typing.show(ui, |ui| coordinates(library, ui)).body_returned.unwrap_or_default());
    if library.track.is_some() {
        picked.extend(track(library, ui));
    }
    picked
}

fn coordinates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    // WHY: two full-width fields in one row would push the panel wider every frame
    ui.columns_const(|[left, right]| {
        picked.extend(field(library, left, Field::Latitude, "Latitude"));
        picked.extend(field(library, right, Field::Longitude, "Longitude"));
    });
    let set = ui.button("Set place").clicked();
    picked.extend(set.then(|| edit::Msg::Commit(Field::Latitude).into()));
    picked
}

fn track(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted(
        "Camera clock ahead of UTC, in hours (e.g. 2 for Paris in summer); \
            blank for the photos' own time or the history's",
    ));
    let mut picked = field(library, ui, Field::Clock, "auto");
    picked.extend(ui.button("Geotag from track").clicked().then(|| tools::Msg::ApplyTrack.into()));
    picked
}

/// One-click buttons for a few of the albums the photo is not in.
fn quick_albums(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let albums = &library.catalog.albums;
    let already = albums.albums_of(entry.path());
    let others = albums.names().filter(|name| !already.contains(name)).take(MOST_ALBUMS);
    let clicked = others.filter(|name| ui.small_button(format!("+ {name}")).clicked());
    clicked.flat_map(chosen::join).collect()
}

const MOST_ALBUMS: usize = 6;

fn albums(library: &Library, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked =
        removable(ui, library.catalog.albums.albums_of(entry.path()).into_iter(), |name| {
            Some(edit::Msg::LeaveAlbum(name.to_owned()).into())
        });
    picked.extend(field(library, ui, Field::Album, "Add to album"));
    if library.catalog.albums.names().next().is_some() {
        picked.extend(ui.horizontal_wrapped(|ui| quick_albums(library, entry, ui)).inner);
    }
    picked
}
