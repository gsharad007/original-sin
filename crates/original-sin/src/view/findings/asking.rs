//! What copying would do, and the question asked before it.

use eframe::egui::{self, Id, Modal, RichText};

use crate::model::{Commit, Findings, Msg};
use crate::text;
use crate::view::widgets::{muted, plain, primary};

/// What copying would do, or that there is nothing to copy.
pub(super) fn outlook(findings: &Findings) -> String {
    let tally = findings.tally;
    let brings = text::brings(tally.brings);
    if tally.copies == 0 && tally.undecided == 0 && tally.left_out == 0 {
        return nothing_new(brings);
    }
    let (size, into) = (text::human_bytes(tally.copy_bytes), findings.request.library.display());
    let (short, left) = (shortage(findings), left_out(tally.left_out));
    format!("{short}{size}{} into {into}{left}", with(brings))
}

fn with(brings: Option<String>) -> String {
    brings.map(|brings| format!(" with {brings},")).unwrap_or_default()
}

fn shortage(findings: &Findings) -> String {
    let short = findings.lacking().map(text::human_bytes);
    short.map(|short| format!("{short} too little room for the ")).unwrap_or_default()
}

fn left_out(count: usize) -> String {
    let left = (count > 0).then(|| format!(", {} left out", text::count(count)));
    left.unwrap_or_default()
}

/// What to say when every photo is in the library already.
fn nothing_new(brings: Option<String>) -> String {
    brings.map_or_else(
        || "You already have all of these.".to_owned(),
        |brings| format!("Adds {brings} to photos you already have."),
    )
}

/// What the library's disk has free, and what to do when that is too little.
fn room(findings: &Findings) -> String {
    let Some(free) = findings.free.map(text::human_bytes) else { return String::new() };
    if findings.lacking().is_none() {
        return format!("The disk has {free} free.");
    }
    format!("The disk has only {free} free. Make room, or leave some out and copy it later.")
}

fn question(copies: usize, undecided: usize) -> String {
    let left_out = format!(" {} undecided will be left out.", text::count(undecided));
    let left_out = if undecided > 0 { left_out.as_str() } else { "" };
    match copies {
        0 => format!("Add these details?{left_out}"),
        copies => format!("Copy {}?{left_out}", text::photos(copies)),
    }
}

const fn agreed(copies: usize) -> &'static str {
    if copies == 0 { "Yes, add" } else { "Yes, copy" }
}

/// Asked over the page before every copy, saying what it would leave out.
pub(super) fn asked(findings: &Findings, ui: &egui::Ui) -> Vec<Msg> {
    if findings.commit != Commit::Confirming {
        return Vec::new();
    }
    let tally = findings.tally;
    let shown = Modal::new(Id::unique("confirm-copy")).show(ui.ctx(), |ui| {
        ui.label(RichText::new(question(tally.copies, tally.undecided)).strong());
        ui.label(muted(outlook(findings)));
        ui.label(muted(room(findings)));
        ui.horizontal(|ui| {
            let fits = findings.lacking().is_none();
            let yes = primary(ui, agreed(tally.copies), fits).clicked().then_some(Msg::Commit);
            let no = plain(ui, text::CANCEL, true).clicked().then_some(Msg::DropCommit);
            yes.or(no)
        })
        .inner
    });
    let closed = shown.should_close().then_some(Msg::DropCommit);
    shown.inner.or(closed).into_iter().collect()
}
