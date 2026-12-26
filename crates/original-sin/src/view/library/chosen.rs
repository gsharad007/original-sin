//! The bar under the photos: what is done most to the chosen photos, or to
//! the one in focus, always in the same places, in the grid and the viewer
//! alike.

use eframe::egui::{self, Button, RichText};
use sin_catalog::{Edit, Flag, Label, Meta, Rating, Rotation};

use super::fixed::{cross, line};
use super::info::apply;
use super::{badges, close_once_done, field, steady_menu};
use crate::app::Msg;
use crate::app::library::{Field, Library, browse, edit, organise};
use crate::view::commands::{self, Command};
use crate::view::keys;
use crate::{text, theme};

/// Room for "100,000 chosen".
const COUNT: f32 = 96.0;
const MENU: f32 = 220.0;

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let photo = library.current().and_then(|at| library.catalog.get(at));
    let meta = photo.map(|entry| entry.meta.clone()).unwrap_or_default();
    let meta = Meta { favorite: library.are_favourites(), ..meta };
    let bar = |ui: &mut egui::Ui| {
        let mut picked: Vec<Msg> = count(library, ui).into_iter().collect();
        ui.add_enabled_ui(photo.is_some(), |ui| {
            picked.extend(judging(&meta, ui));
            ui.separator();
            picked.extend(filing(library, ui));
        });
        picked
    };
    ui.horizontal_centered(bar).inner
}

/// How many photos what follows is done to, and letting them go.
fn count(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let count = library.selected.len();
    let words = RichText::new(format!("{} chosen", text::count(count)));
    let words = if count > 1 { words.color(theme::ACCENT) } else { words.color(theme::MUTED) };
    line(ui, COUNT, words);
    let none = keys::with_key(ui, "Choose none", "grid.none");
    cross(ui, count > 0, &none).then(|| browse::Msg::SelectNone.into())
}

fn judging(meta: &Meta, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = stars(meta.rating, ui);
    ui.separator();
    picked.extend(marks(meta, ui));
    ui.separator();
    picked.extend(labels(meta.label, ui));
    picked
}

fn starred(stars: u8, ui: &egui::Ui) -> String {
    keys::with_key(ui, &format!("{stars} stars"), &format!("mark.{stars}"))
}

/// One to five stars; clicking the lit top star clears the rating.
fn stars(rating: Rating, ui: &mut egui::Ui) -> Vec<Msg> {
    let lit = |stars| if rating.stars() >= stars { "\u{2605}" } else { "\u{2606}" };
    let clicked = (1..=Rating::MAX).filter(|&stars| {
        let star = ui.add(Button::new(lit(stars)).frame(false));
        star.on_hover_text(starred(stars, ui)).clicked()
    });
    let rated =
        clicked.filter_map(|stars| Rating::new(if rating.stars() == stars { 0 } else { stars }));
    rated.map(|rating| apply(Edit::Rate(rating))).collect()
}

/// The commands that do what the marks below do.
const MARKS: [&str; 5] = ["mark.favourite", "mark.pick", "mark.reject", "mark.left", "mark.right"];

/// Favourite, the flags and turning, those that are on lit.
fn marks(meta: &Meta, ui: &mut egui::Ui) -> Vec<Msg> {
    let flag = |flag| Edit::Flag(if meta.flag == flag { Flag::Unflagged } else { flag });
    let turn = |quarters| Edit::Rotate(Rotation::quarter_turns(quarters));
    let is = |flag| meta.flag == flag;
    let marks = [
        ("\u{2665}", "Favourite", meta.favorite, Edit::Favorite(!meta.favorite)),
        ("\u{2691}", "Pick", is(Flag::Picked), flag(Flag::Picked)),
        ("\u{2297}", "Reject", is(Flag::Rejected), flag(Flag::Rejected)),
        ("\u{27f2}", "Turn left", false, turn(3)),
        ("\u{27f3}", "Turn right", false, turn(1)),
    ];
    let clicked = marks.into_iter().zip(MARKS).filter(|((sign, name, on, _), id)| {
        let hint = keys::with_key(ui, name, id);
        let mark = Button::selectable(*on, *sign).min_size(egui::vec2(24.0, 0.0));
        ui.add(mark).on_hover_text(hint).clicked()
    });
    clicked.map(|((.., change), _)| apply(change)).collect()
}

fn labels(current: Option<Label>, ui: &mut egui::Ui) -> Vec<Msg> {
    let clicked = Label::ALL.into_iter().filter(|&label| {
        let mark = if current == Some(label) { "\u{2b1b}" } else { "\u{25a0}" };
        let mark = RichText::new(mark).color(badges::label_color(label));
        let button = Button::new(mark).frame(false).min_size(egui::vec2(16.0, 0.0));
        let id = format!("mark.{}", label.name().to_lowercase());
        ui.add(button).on_hover_text(keys::with_key(ui, label.name(), &id)).clicked()
    });
    clicked.map(|label| apply(Edit::Label((current != Some(label)).then_some(label)))).collect()
}

const MENUS: [(&str, &[Command]); 2] = [("Share", &commands::SHARING), ("Make", &commands::MAKING)];

/// Albums, tags, sharing, making and the trash.
fn filing(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let album = steady_menu(ui, "Add to album", |ui| album_menu(library, ui));
    let tag = steady_menu(ui, "Tag", |ui| tag_menu(library, ui));
    let shown = MENUS.map(|(name, offered)| {
        ui.menu_button(name, |ui| commands::buttons(offered, library, ui)).inner
    });
    let trash = trash(ui).then(|| organise::Msg::Trash.into());
    [album, tag].into_iter().chain(shown).flatten().flatten().chain(trash).collect()
}

fn trash(ui: &mut egui::Ui) -> bool {
    let hint = keys::with_key(ui, "Move to trash\u{2026}", "file.trash");
    ui.button("\u{1f5d1}").on_hover_text(hint).clicked()
}

fn tag_menu(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(MENU);
    let picked = field(library, ui, Field::Tag, "beach, Places/France");
    close_once_done(&picked, ui);
    picked
}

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
fn join(name: &str) -> [Msg; 2] {
    [edit::Msg::Draft(Field::Album, name.to_owned()).into(), edit::Msg::Commit(Field::Album).into()]
}
