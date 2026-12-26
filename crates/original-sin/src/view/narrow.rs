//! Finding files among those an import would bring, to leave some out or
//! bring only some.

use eframe::egui::{self, TextEdit};
use sin_core::Choice;
use sin_engine::Unreadable;

use super::keys::{here, with_key};
use super::widgets::muted;
use crate::model::{Findings, Msg};
use crate::text;

const HINT: &str = "Album, folder, day, camera, photo or video";
const EDITED: &str = "Leaves out each version edited in Google Photos that still looks like its \
    original, if that comes too or is in your library already. Bring takes any back in.";
/// The most unreadable files named at once.
const NAMED: usize = 20;

pub(super) fn show(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let one = shortcuts(findings, ui);
    let row = ui.horizontal_wrapped(|ui| {
        let typed = search(&findings.narrow, ui);
        let chosen = buttons(findings, ui);
        unread(findings, ui);
        typed.into_iter().chain(chosen).collect::<Vec<_>>()
    });
    one.into_iter().chain(row.inner).collect()
}

/// The keys that choose for the row picked, or pick another.
fn shortcuts(findings: &Findings, ui: &egui::Ui) -> Option<Msg> {
    let moved = here(ui, "review.previous").then_some(false);
    if let Some(after) = moved.or_else(|| here(ui, "review.next").then_some(true)) {
        return findings.neighbour(after).map(Msg::Select);
    }
    let leave = here(ui, "review.keep").then_some(Choice::KeepOriginal);
    leave.or_else(|| here(ui, "review.import").then_some(Choice::ImportTakeout)).map(Msg::Decide)
}

fn search(narrow: &str, ui: &mut egui::Ui) -> Option<Msg> {
    let mut words = narrow.to_owned();
    let field = TextEdit::singleline(&mut words)
        .hint_text(HINT)
        .desired_width(260.0)
        .min_size(egui::vec2(260.0, 28.0))
        .align(egui::Align2::LEFT_CENTER);
    ui.add(field).changed().then_some(Msg::Narrow(words))
}

/// The choices for the row picked, then for all rows listed.
fn buttons(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let labels = [with_key(ui, "Leave out", "review.keep"), with_key(ui, "Bring", "review.import")];
    let one = choice(ui, &labels, findings.selected.is_some()).map(Msg::Decide);
    let labels = ["Leave out all listed", "Bring all listed"].map(str::to_owned);
    let all = choice(ui, &labels, !findings.visible.is_empty()).map(Msg::DecideListed);
    let edited = button(ui, "Leave out edited", findings.tally.edited > 0).on_hover_text(EDITED);
    let edited = edited.clicked().then_some(Msg::LeaveOutEdited);
    one.into_iter().chain(all).chain(edited).collect()
}

/// A button only as wide as it needs to be, as there are many in the row.
fn button(ui: &mut egui::Ui, label: &str, able: bool) -> egui::Response {
    ui.add_enabled(able, egui::Button::new(label).min_size(egui::vec2(0.0, 28.0)))
}

/// Buttons to leave out and to bring, by their labels.
fn choice(ui: &mut egui::Ui, labels: &[String; 2], able: bool) -> Option<Choice> {
    let [leave, bring] = labels.each_ref().map(|label| button(ui, label, able).clicked());
    let leave = leave.then_some(Choice::KeepOriginal);
    leave.or_else(|| bring.then_some(Choice::ImportTakeout))
}

/// How many files hold nothing or could not be read, naming the first.
fn unread(findings: &Findings, ui: &mut egui::Ui) {
    let files = &findings.scan.unreadable;
    if !files.is_empty() {
        let count = format!("{} empty or unreadable", text::count(files.len()));
        ui.label(muted(count)).on_hover_text(first_of(files));
    }
}

fn first_of(files: &[Unreadable]) -> String {
    let named = files.iter().take(NAMED);
    let mut lines: Vec<String> =
        named.map(|file| format!("{}: {}", file.path.display(), file.reason)).collect();
    lines.extend((files.len() > NAMED).then(|| "The report names them all.".to_owned()));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_files_are_named_and_the_report_for_more() {
        let files = |count: usize| {
            let file = |n: usize| Unreadable::new(format!("e{n}.jpg"), &"it is empty");
            first_of(&(0..count).map(file).collect::<Vec<_>>())
        };
        assert_eq!(files(2), "e0.jpg: it is empty\ne1.jpg: it is empty");
        assert_eq!((files(NAMED).lines().count(), files(NAMED + 9).lines().count()), (20, 21));
        assert!(files(NAMED + 1).ends_with("The report names them all."));
    }
}
