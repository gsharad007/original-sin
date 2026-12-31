//! The photo context menu and the Tools menu.

use eframe::egui::{self, Button};
use sin_catalog::develop::{Adjust, Develop, Finish};
use sin_catalog::{Edit, Flag, Rating};

use super::{chosen, close_once_done, field, muted, retouch, steady_menu};
use crate::app::Msg;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::{Field, Library, Tool, edit, organise, tools, viewer};
use crate::app::palette;
use crate::view::{commands, keys};

mod backup;
mod settings;
pub(super) mod sharing;
use settings::{cache, library_folders, screen_colours, speed};

fn item(ui: &mut egui::Ui, label: &str, msg: impl Into<Msg>) -> Option<Msg> {
    ui.button(label).clicked().then(|| msg.into())
}

/// An item with the key of its command after its name.
fn keyed(ui: &mut egui::Ui, (label, id): (&str, &str), msg: impl Into<Msg>) -> Option<Msg> {
    let label = keys::with_key(ui, label, id);
    item(ui, &label, msg)
}

fn apply(ui: &mut egui::Ui, label: &str, change: Edit) -> Option<Msg> {
    item(ui, label, edit::Msg::Apply(change))
}

/// What a right-click on a photo offers.
pub(super) fn photo(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = opening(library, ui);
    ui.separator();
    picked.extend(judging(library, ui).into_iter().flatten());
    ui.menu_button("Rating", |ui| picked.extend(ratings(ui).into_iter().flatten()));
    ui.menu_button("Edits", |ui| picked.extend(edits(library, ui).into_iter().flatten()));
    steady_menu(ui, "Add to album", |ui| picked.extend(chosen::album_menu(library, ui)));
    ui.menu_button("Share", |ui| picked.extend(sharing::show(library, ui)));
    if library.faces.chosen.is_some() {
        picked.extend(super::faces::not_them(library, ui));
    }
    ui.separator();
    picked.extend(files(ui).into_iter().flatten());
    picked
}

/// Looking at the photo, or editing it.
fn opening(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(at) = library.current() else { return Vec::new() };
    let mut picked: Vec<Msg> =
        keyed(ui, ("Open", "grid.open"), viewer::Msg::Open(at)).into_iter().collect();
    if ui.button(keys::with_key(ui, "Edit", "edit.panel")).clicked() {
        picked.extend(retouch::open_editor(at));
    }
    picked
}

/// Favourite and flags: only those that would change something.
fn judging(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let meta = library.current().and_then(|at| library.catalog.get(at)).map(|entry| &entry.meta);
    let favorite = library.are_favourites();
    let flag = meta.map_or(Flag::Unflagged, |meta| meta.flag);
    let label = if favorite { "Unfavourite" } else { "Favourite" };
    let label = keys::with_key(ui, label, "mark.favourite");
    let mut picked = vec![apply(ui, &label, Edit::Favorite(!favorite))];
    let flags = [
        (("Pick", "mark.pick"), Flag::Picked),
        (("Reject", "mark.reject"), Flag::Rejected),
        (("Unflag", "mark.unflag"), Flag::Unflagged),
    ];
    let others = flags.into_iter().filter(|(_, other)| *other != flag);
    picked
        .extend(others.map(|(label, other)| keyed(ui, label, edit::Msg::Apply(Edit::Flag(other)))));
    picked
}

/// Showing, moving, renaming and binning the file.
fn files(ui: &mut egui::Ui) -> [Option<Msg>; 5] {
    [
        item(ui, "Show in folder", tools::Msg::Run(Tool::ShowInFolder)),
        item(ui, "Open in default app", tools::Msg::Run(Tool::OpenFile)),
        item(ui, "Move to folder\u{2026}", organise::Msg::Move),
        keyed(ui, ("Rename\u{2026}", "file.rename"), organise::Msg::Rename),
        keyed(ui, ("Move to trash\u{2026}", "file.trash"), organise::Msg::Trash),
    ]
}

/// Picasa's one-click fixes for every chosen photo, and moving edits from
/// one photo to others.
fn edits(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let mut picked = vec![
        fix(ui, "\u{2728} I'm feeling lucky", Adjust::Lucky),
        fix(ui, "Auto contrast", Adjust::AutoContrast(true)),
        fix(ui, "Auto colour", Adjust::AutoColour(true)),
        fix(ui, "Black & white", Adjust::Finish(Finish::BlackWhite)),
        fix(ui, "Sepia", Adjust::Finish(Finish::Sepia)),
        fix(ui, "Sharpen", Adjust::Sharpen(40)),
    ];
    ui.separator();
    picked.extend(moving(library, ui));
    picked.extend(presets(library, ui));
    picked.extend(copies(library, ui));
    picked
}

/// Another set of edits for the chosen photos' files, or taking virtual
/// copies away.
fn copies(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    ui.separator();
    let mut picked =
        vec![keyed(ui, ("Make virtual copy", "file.copy"), organise::Msg::VirtualCopy)];
    if library.only_copies() {
        picked.push(item(ui, "Remove virtual copy\u{2026}", organise::Msg::Trash));
    }
    picked
}

/// Each preset, to give to every chosen photo.
fn presets(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let kept = &library.retouch.presets;
    let menu = ui.add_enabled_ui(!kept.is_empty(), |ui| {
        ui.menu_button("Apply preset", |ui| {
            let given = kept
                .iter()
                .enumerate()
                .map(|(at, preset)| item(ui, &preset.name, Retouch::ApplyPreset(at)));
            given.collect::<Vec<_>>()
        })
    });
    menu.inner.inner.unwrap_or_default()
}

fn fix(ui: &mut egui::Ui, label: &str, change: Adjust) -> Option<Msg> {
    item(ui, label, Retouch::Adjust(change))
}

/// Copying edits from one photo, pasting them on others, or dropping them.
fn moving(library: &Library, ui: &mut egui::Ui) -> [Option<Msg>; 3] {
    let copy = item(ui, "Copy edits", Retouch::Copy);
    let paste = ui.add_enabled(library.retouch.copied.is_some(), Button::new("Paste edits"));
    let paste = paste.clicked().then(|| Retouch::Paste.into());
    [copy, paste, fix(ui, "Reset edits", Adjust::All(Develop::default()))]
}

fn ratings(ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    (0..=Rating::MAX)
        .map(|stars| {
            let given = "\u{2605}".repeat(usize::from(stars));
            let label = if stars == 0 { "No stars".to_owned() } else { given };
            let label = keys::with_key(ui, &label, &format!("mark.{stars}"));
            Rating::new(stars).and_then(|rating| apply(ui, &label, Edit::Rate(rating)))
        })
        .collect()
}

/// One menu of the Tools menu: its name and what it shows.
type Menu = (&'static str, fn(&Library, &mut egui::Ui) -> Vec<Msg>);

const TOOLS: [Menu; 5] = [
    ("Make", |library, ui| commands::buttons(&commands::MAKING, library, ui)),
    ("Share", sharing::show),
    ("Find", finding),
    ("Library", keeping),
    ("Settings", settings),
];

/// Everything that is done to many photos at once or to the library, in a
/// few short menus, with the finder first.
pub(super) fn tools(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let find = Button::new("Do or find anything\u{2026}")
        .right_text(muted(keys::key_of(ui, "app.finder")));
    let find = ui.add(find).clicked().then(|| palette::Msg::Open.into());
    let keys =
        ui.add(Button::new("Every key\u{2026}").right_text(muted(keys::key_of(ui, "app.keys"))));
    let keys = keys.clicked().then_some(Msg::Keys(true));
    ui.separator();
    find.into_iter().chain(keys).chain(menus(&TOOLS, library, ui)).collect()
}

fn menus(menus: &[Menu], library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let shown = menus.iter().map(|(name, show)| ui.menu_button(*name, |ui| show(library, ui)));
    shown.filter_map(|menu| menu.inner).flatten().collect()
}

/// Menus of settings, which stay open while they are changed.
fn settled(menus: &[Menu], library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let shown = menus.iter().map(|(name, show)| steady_menu(ui, name, |ui| show(library, ui)));
    shown.flatten().flatten().collect()
}

fn finding(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = commands::buttons(&commands::FINDING, library, ui);
    ui.separator();
    picked.extend(commands::buttons(&commands::PLACING, library, ui));
    picked.extend(super::growing::menu(library, ui));
    picked
}

fn keeping(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = menus(&[("Backup", backup::show), ("Folders", library_folders)], library, ui);
    picked.extend(settled(&[("Fix dates", dates)], library, ui));
    picked.into_iter().chain(commands::buttons(&commands::KEEPING, library, ui)).collect()
}

fn settings(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let own: [Menu; 3] = [
        ("Speed or quality", speed),
        ("Thumbnail cache", cache),
        ("Screen colours", screen_colours),
    ];
    settled(&own, library, ui)
}

/// Picasa's "Adjust date and time": shift or set the chosen photos' times.
/// The corrected time goes in the sidecar; the file keeps its own.
fn dates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Move the times by, e.g. +2h or -1d 30m");
    let mut picked = field(library, ui, Field::Shift, "+1h");
    picked.extend(item(ui, "Shift chosen photos", edit::Msg::Commit(Field::Shift)));
    ui.separator();
    ui.label("Or set them to a time, or as much as you know:\nJune 1987, summer 1987, about 1987, 1980s, 1983-1987");
    picked.extend(field(library, ui, Field::Taken, "2024-03-01 10:00"));
    picked.extend(item(ui, "Set chosen photos", edit::Msg::Commit(Field::Taken)));
    close_once_done(&picked, ui);
    ui.separator();
    picked.extend(apply(ui, "Back to the camera's times", Edit::Taken(None)));
    picked
}
