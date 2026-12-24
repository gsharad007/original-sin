//! The dialog that makes a file again: what the file is, how and from what
//! it was made, and where the new one goes, before anything is made.

use eframe::egui::{self, Button, RichText};
use sin_catalog::Making;

use super::{dialog_over, fixed, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::remake::{Msg as Remake, Remaking, name_of};

const WIDTH: f32 = 460.0;
/// The width of the words at the start of each row.
const NAMES: f32 = 44.0;
/// The room for what is said below the rows, two lines of it.
const SAID: f32 = 36.0;

const NEW: &str = "It is saved as a new file. The originals and the file made before stay as \
    they are.";

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(remaking) = &library.remaking else { return Vec::new() };
    let make = remaking.ready.is_ok().then(|| Remake::Make.into());
    dialog_over((ui, "remake"), (make, Remake::Close.into()), |ui| dialog(remaking, ui))
}

fn dialog(remaking: &Remaking, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_width(WIDTH);
    ui.label(RichText::new("Make again").strong().size(16.0));
    for (name, words) in rows(remaking) {
        row(ui, name, words);
    }
    fixed::slot(ui, ("remake", SAID), |ui| ui.label(muted(said(remaking))));
    ui.horizontal(|ui| buttons(remaking, ui)).inner
}

fn row(ui: &mut egui::Ui, name: &str, words: String) {
    ui.horizontal(|ui| {
        fixed::cell(ui, NAMES, |ui| ui.label(muted(name)));
        fixed::line(ui, ui.available_width(), words);
    });
}

/// What is known of the file: always the same rows, empty until it is.
fn rows(remaking: &Remaking) -> [(&'static str, String); 5] {
    let making = remaking.told.as_ref().map(|told| &told.making);
    let of = |words: fn(&Making) -> String| making.map(words).unwrap_or_default();
    let (what, how) = (of(|making| making.what.clone()), of(|making| how(&making.settings)));
    let file = remaking.file.as_deref().map(name_of).unwrap_or_default();
    let (from, saved) = (of(Making::summary), remaking.ready.clone().unwrap_or_default());
    [("File", file), ("What", what), ("How", how), ("From", from), ("Saved", saved)]
}

/// The settings in words: `format JPEG, longest side 2048, not spaced`.
fn how(settings: &[(String, String)]) -> String {
    let words = settings.iter().map(|(name, value)| match (spaced(name), value.as_str()) {
        (name, "true") => name,
        (name, "false") => format!("not {name}"),
        (name, value) => format!("{name} {value}"),
    });
    words.collect::<Vec<_>>().join(", ")
}

/// `LongestSide` as `longest side`.
fn spaced(name: &str) -> String {
    let parts = name.split_inclusive(|_: char| true).map(|letter| {
        let lower = letter.to_lowercase();
        if lower == letter { lower } else { format!(" {lower}") }
    });
    parts.collect::<String>().trim_start().to_owned()
}

/// What is to be known before saying yes, or why it cannot be made yet.
fn said(remaking: &Remaking) -> String {
    let making = remaking.told.as_ref().map(|told| &told.making);
    let other = making.filter(|making| !making.is_this_version()).map(|making| {
        format!(" {} made it: this version may draw it a little otherwise.", making.app)
    });
    let fine = |_: &String| format!("{NEW}{}", other.unwrap_or_default());
    remaking.ready.as_ref().map_or_else(Clone::clone, fine)
}

/// A button, and what it sends.
type Way = (&'static str, fn() -> Remake);

/// The ways on, each always in its place; finding the music comes last, as
/// it is there only for videos that lack theirs.
const WAYS: [Way; 4] = [
    ("Yes, make it again", || Remake::Make),
    ("Cancel", || Remake::Close),
    ("Choose a file\u{2026}", || Remake::Choose),
    ("Find the music\u{2026}", || Remake::FindMusic),
];

fn buttons(remaking: &Remaking, ui: &mut egui::Ui) -> Vec<Msg> {
    let music = remaking.wants_music().map(|_| true);
    let there = [Some(remaking.ready.is_ok()), Some(true), Some(true), music];
    let shown = WAYS.iter().zip(there).filter_map(|(way, usable)| Some((way, usable?)));
    let clicked =
        shown.filter(|((name, _), usable)| ui.add_enabled(*usable, Button::new(*name)).clicked());
    clicked.map(|((_, msg), _)| msg().into()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_told_in_words() {
        let making = Making::new("copy", Vec::new())
            .with("Format", &"JPEG")
            .with("LongestSide", &2048)
            .with("White", &true)
            .with("Spaced", &false);
        assert_eq!(how(&making.settings), "format JPEG, longest side 2048, white, not spaced");
    }
}
