//! The sheet of keys: every key on one page, shown by a question mark, F1
//! or the Tools menu.

use eframe::egui::{self, Id, Key, Modal, Modifiers, RichText, vec2};

use super::library::muted;
use super::reach;
use crate::app::{App, Msg};
use crate::theme;

type Group = (&'static str, &'static [(&'static str, &'static str)]);

const ANYWHERE: Group = (
    "Anywhere",
    &[
        ("G", "Letters to type for a click"),
        ("Shift + letters", "Right-click instead"),
        ("Ctrl+G", "The same, from a text field"),
        ("Ctrl+K", "Do or find anything"),
        ("Ctrl+1  2  3", "Library, Import, Map"),
        ("/  Ctrl+F", "Search"),
        ("Enter", "The purple button"),
        ("Esc", "Leave, close, go back"),
        ("?  F1", "These keys"),
    ],
);
const GRID: Group = (
    "All photos",
    &[
        ("Arrows", "Move"),
        ("Shift + arrows", "Choose a run"),
        ("Ctrl + arrows", "Move, choosing nothing"),
        ("Space", "Choose one more, or let it go"),
        ("Ctrl+A  Esc", "Choose all, none"),
        ("Enter", "Open"),
        ("S", "Sort through"),
        ("H", "Highlights"),
        ("+  -", "Larger, smaller"),
    ],
);
const MARKS: Group = (
    "Marking",
    &[
        ("1 - 5  0", "Stars, none"),
        ("F", "Favourite"),
        ("P  X  U", "Pick, reject, neither"),
        ("6  7  8  9  V", "Colour labels, left to right"),
        ("L  R", "Turn left, right"),
        ("T  A", "Tag, album"),
        ("W  D", "Who, describe (caption)"),
        ("Ctrl+Z", "Undo"),
        ("Ctrl+Shift+Z", "Redo"),
    ],
);
const FILES: Group = (
    "Files and panels",
    &[
        ("F2  Del", "Rename, move to trash"),
        ("Ctrl+E  Ctrl+P", "Export, print"),
        ("Ctrl+'", "Virtual copy"),
        ("B  I", "Collections, info"),
        ("[  ]", "Tab before, after"),
    ],
);
const PHOTO: Group = (
    "One photo",
    &[
        ("Left  Right", "Previous, next"),
        ("Z  +  -", "Full size, nearer, further"),
        ("Space", "Slideshow, or play a video"),
        ("C", "Compare"),
        ("N", "Boxes round faces"),
        ("I  O  M", "Video: start, end, sound"),
    ],
);
const EDITING: Group = (
    "Editing",
    &[
        ("E", "Edit, or stop"),
        ("Down  Up", "Next, previous slider"),
        ("Left  Right", "Slide it"),
        ("O", "Hold to see the original"),
        ("Arrows", "Move a tool in hand"),
        ("Shift + arrows", "Move it further"),
        ("Space", "Use it; for a box, start and end"),
        ("Enter", "Apply the crop"),
    ],
);
const SORTING: Group = (
    "Sorting through",
    &[("Right  P", "Keep"), ("Left  X", "Bin"), ("Up  F", "Favourite"), ("Down", "Go back one")],
);
const MAP: Group = (
    "Map",
    &[("Arrows  +  -", "Move, zoom"), ("Enter", "Photos nearest the middle"), ("0", "Fit all")],
);
const IMPORT: Group = ("Import", &[("K  I", "Keep mine, import"), ("Right", "Decide later")]);

const COLUMNS: [&[Group]; 3] =
    [&[ANYWHERE, GRID, MAP], &[MARKS, FILES, SORTING], &[PHOTO, EDITING, IMPORT]];

const COLUMN: f32 = 260.0;
const KEYS: f32 = 92.0;

/// The keys that show the sheet, or put it away again.
pub(super) fn turned(app: &App, ui: &egui::Ui) -> Option<Msg> {
    if app.palette.is_some() || reach::typing(ui.ctx()) {
        return None;
    }
    let asked = ui.input_mut(|input| {
        let mark = input.events.contains(&egui::Event::Text("?".into()));
        input.consume_key(Modifiers::NONE, Key::F1) || mark
    });
    asked.then_some(Msg::Keys(!app.keys))
}

pub(super) fn show(app: &App, ui: &egui::Ui) -> Option<Msg> {
    if !app.keys {
        return None;
    }
    let shown = Modal::new(Id::unique("keys")).show(ui.ctx(), |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 1.0);
        ui.horizontal_top(|ui| COLUMNS.iter().for_each(|groups| column(groups, ui)));
    });
    shown.should_close().then_some(Msg::Keys(false))
}

fn column(groups: &[Group], ui: &mut egui::Ui) {
    ui.vertical(|ui| {
        ui.set_width(COLUMN);
        for (name, keys) in groups {
            ui.label(RichText::new(*name).strong().color(theme::ACCENT));
            keys.iter().for_each(|line| row(*line, ui));
            ui.add_space(6.0);
        }
    });
}

fn row((keys, does): (&str, &str), ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (place, _) = ui.allocate_exact_size(vec2(KEYS, 14.0), egui::Sense::hover());
        let middle = egui::Align2::LEFT_CENTER;
        let font = egui::FontId::proportional(11.5);
        ui.painter().text(place.left_center(), middle, keys, font, egui::Color32::WHITE);
        ui.label(muted(does).small());
    });
}

/// Whether the sheet has this key, by the name the menus give it.
#[cfg(test)]
pub(super) fn lists(key: &str) -> bool {
    let lines = COLUMNS.iter().copied().flatten().flat_map(|(_, keys)| keys.iter());
    lines.into_iter().any(|(keys, _)| keys.split("  ").any(|one| one == key))
}
