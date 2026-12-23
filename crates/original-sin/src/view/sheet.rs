//! The page of keys: every key there is, by where it applies, and the way
//! to change them. It is made from the commands themselves, so it says
//! what the keys do now.

mod changing;
mod listed;

use eframe::egui::{self, Id, Key, Modal, Modifiers, RichText, ScrollArea, vec2};

use super::library::muted;
use crate::app::keymap::{self, Keymap, Scheme};
use crate::app::{App, Msg};
use crate::theme;
use listed::{Line, Part, parts, spread};

const COLUMN: f32 = 268.0;
const KEYS: f32 = 104.0;
const LINE: f32 = 14.0;
/// What the window needs beside the columns, and above and below them.
const EDGE: f32 = 44.0;
const FOOT: f32 = 100.0;

pub(super) fn show(app: &App, ui: &egui::Ui) -> Vec<Msg> {
    if app.changing.is_some() {
        return changing::show(app, ui);
    }
    if app.keys { page(&app.keymap, ui) } else { Vec::new() }
}

fn page(keymap: &Keymap, ui: &egui::Ui) -> Vec<Msg> {
    let window = ui.ctx().content_rect().size();
    // WHY: it is put in the middle by its size when last shown, so each size has its own
    let id = Id::unique("keys").with((count(window.x), window.y.to_bits()));
    let shown = Modal::new(id).show(ui.ctx(), |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 1.0);
        ui.style_mut().interaction.selectable_labels = false;
        columns(keymap, ui);
        ui.separator();
        foot(keymap, ui)
    });
    let closed = shown.should_close();
    shown.inner.into_iter().chain(closed.then_some(Msg::Keys(false))).collect()
}

fn columns(keymap: &Keymap, ui: &mut egui::Ui) {
    let window = ui.ctx().content_rect().size();
    let columns = spread(parts(keymap), count(window.x));
    let area = ScrollArea::vertical().max_height(window.y - FOOT);
    let area = area.min_scrolled_height(window.y - FOOT);
    area.show(ui, |ui| {
        ui.spacing_mut().interact_size.y = LINE;
        ui.scroll_with_delta(vec2(0.0, turned(ui)));
        let draw = |ui: &mut egui::Ui| columns.iter().map(|parts| column(parts, ui)).count();
        ui.horizontal_top(draw);
    });
}

/// How far the keys turn the page.
fn turned(ui: &egui::Ui) -> f32 {
    const FAR: [(Key, f32); 4] = [
        (Key::ArrowUp, 60.0),
        (Key::ArrowDown, -60.0),
        (Key::PageUp, 400.0),
        (Key::PageDown, -400.0),
    ];
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    FAR.into_iter().filter(|(key, _)| pressed(*key)).map(|(_, far)| far).sum()
}

/// How many columns fit side by side.
fn count(width: f32) -> usize {
    let fits = |count: &u8| f32::from(*count).mul_add(COLUMN, EDGE) < width;
    usize::from([4, 3, 2].into_iter().find(fits).unwrap_or(1))
}

/// The set of keys to start from, and the way to change single ones.
fn foot(keymap: &Keymap, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let mut picked = sets(keymap, ui);
        let change = ui.button("Change the keys\u{2026}").clicked();
        picked.extend(change.then(|| keymap::Msg::Change(true).into()));
        picked
    })
    .inner
}

fn sets(keymap: &Keymap, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted("Keys"));
    let sets = Scheme::ALL.into_iter();
    let clicked = sets.filter(|&set| ui.radio(keymap.scheme == set, set.name()).clicked());
    clicked.map(|set| keymap::Msg::Start(set).into()).collect()
}

fn column(parts: &[Part], ui: &mut egui::Ui) {
    ui.vertical(|ui| {
        ui.set_width(COLUMN - 6.0);
        for part in parts {
            block(part, ui);
        }
    });
}

fn block((name, lines): &Part, ui: &mut egui::Ui) {
    ui.label(RichText::new(*name).strong().color(theme::ACCENT));
    for line in lines {
        row(line, ui);
    }
    ui.add_space(6.0);
}

fn row((keys, does): &Line, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (place, _) = ui.allocate_exact_size(vec2(KEYS, LINE), egui::Sense::hover());
        let middle = egui::Align2::LEFT_CENTER;
        let font = egui::FontId::proportional(11.5);
        ui.painter().text(place.left_center(), middle, keys, font, egui::Color32::WHITE);
        ui.add(egui::Label::new(muted(*does).small()).truncate());
    });
}
