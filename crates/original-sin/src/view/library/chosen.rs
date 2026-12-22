//! The bar under the grid while several photos are chosen: what is done
//! most with many photos at once, one click away.

use eframe::egui::{self, RichText};
use sin_catalog::{Edit, Flag, Rating, Rotation};

use super::actions::{self, Action};
use super::{close_once_done, field, info, steady_menu};
use crate::app::Msg;
use crate::app::library::{Field, Library, browse, edit, organise};
use crate::{text, theme};

/// Whether enough photos are chosen for the bar to be of use.
pub(super) fn wanted(library: &Library) -> bool {
    library.selected.len() > 1
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal_wrapped(|ui| {
        let count = text::count(library.selected.len());
        ui.label(RichText::new(format!("{count} chosen")).color(theme::ACCENT).strong());
        let clear = ui.button("\u{2716}").on_hover_text("Choose none (Esc)").clicked();
        let mut picked: Vec<Msg> =
            clear.then(|| browse::Msg::SelectNone.into()).into_iter().collect();
        picked.extend(info::stars(Rating::default(), ui));
        picked.extend(marks(ui));
        picked.extend(filed(library, ui));
        picked.extend(given(library, ui));
        let trash = ui.button("\u{1f5d1}").on_hover_text("Move to trash\u{2026} (Del)").clicked();
        picked.extend(trash.then(|| organise::Msg::Trash.into()));
        picked
    })
    .inner
}

/// The menus that share the photos and make new things of them.
fn given(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let menus: [(&str, &[Action]); 2] = [("Share", &actions::SHARING), ("Make", &actions::MAKING)];
    let shown = menus.map(|(name, actions)| {
        ui.menu_button(name, |ui| actions::buttons(actions, library, ui)).inner
    });
    shown.into_iter().flatten().flatten().collect()
}

const MARKS: [(&str, &str, Edit); 3] = [
    ("\u{2665}", "Favourite (F)", Edit::Favorite(true)),
    ("\u{2691}", "Pick (P)", Edit::Flag(Flag::Picked)),
    ("\u{2297}", "Reject (X)", Edit::Flag(Flag::Rejected)),
];

fn marks(ui: &mut egui::Ui) -> Vec<Msg> {
    let turn = ("\u{27f3}", "Turn right (R)", Edit::Rotate(Rotation::quarter_turns(1)));
    let marks = MARKS.into_iter().chain([turn]);
    let clicked = marks.filter(|(sign, hover, _)| ui.button(*sign).on_hover_text(*hover).clicked());
    clicked.map(|(_, _, change)| edit::Msg::Apply(change).into()).collect()
}

/// Putting the photos in an album, or tagging them.
fn filed(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    steady_menu(ui, "Add to album", |ui| picked.extend(album_menu(library, ui)));
    steady_menu(ui, "Tag", |ui| {
        ui.set_max_width(MENU);
        picked.extend(field(library, ui, Field::Tag, "beach, Places/France"));
        close_once_done(&picked, ui);
    });
    picked
}

const MENU: f32 = 220.0;

/// A new album by name, or any there is already.
pub(super) fn album_menu(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(MENU);
    let mut picked = field(library, ui, Field::Album, "New album");
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        let clicked = library.catalog.albums.names().filter(|name| ui.button(*name).clicked());
        picked.extend(clicked.flat_map(join));
    });
    close_once_done(&picked, ui);
    picked
}

/// Puts the chosen photos in the album of this name.
pub(super) fn join(name: &str) -> [Msg; 2] {
    [edit::Msg::Draft(Field::Album, name.to_owned()).into(), edit::Msg::Commit(Field::Album).into()]
}
