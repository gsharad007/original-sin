//! The dialog for sharing an album with family: their email addresses, and
//! whether they may add photos of their own.

use eframe::egui::{self, Id, Modal, RichText, TextEdit};

use super::muted;
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::family::{Asking, Msg as Family};

/// What the addresses field is called.
const ADDRESSES: &str = "Their email addresses, separated by commas";

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(album) = library.sharing.album.as_deref() else { return Vec::new() };
    let shown =
        Modal::new(Id::unique("family")).show(ui.ctx(), |ui| dialog(album, &library.sharing, ui));
    let close = shown.should_close();
    let mut picked = shown.inner;
    if close {
        picked.push(Family::Close.into());
    }
    picked
}

fn dialog(album: &str, asking: &Asking, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(440.0);
    ui.label(
        RichText::new(format!("Share \u{201c}{album}\u{201d} with family")).strong().size(16.0),
    );
    ui.add_space(6.0);
    let mut picked = people(asking, ui);
    let mut can_add = asking.can_add;
    if ui.checkbox(&mut can_add, "They may add photos of their own").changed() {
        picked.push(Family::CanAdd(can_add).into());
    }
    ui.add_space(4.0);
    ui.label(muted(
        "A folder of copies, made as the export settings say, is put in your Google Drive \
            and shared with them; Google emails each of them a link. Update shared albums \
            sends what changed and brings in what they added, into the library's Shared \
            albums folder.",
    ));
    ui.add_space(10.0);
    picked.extend(buttons(ui));
    picked
}

/// The addresses, as written.
fn people(asking: &Asking, ui: &mut egui::Ui) -> Vec<Msg> {
    let label = ui.label(ADDRESSES);
    let mut people = asking.people.clone();
    let written = TextEdit::multiline(&mut people).desired_rows(2).hint_text("ann@example.com");
    let changed = ui.add(written.desired_width(f32::INFINITY)).labelled_by(label.id).changed();
    changed.then(|| Family::People(people).into()).into_iter().collect()
}

fn buttons(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let share = ui.button("Share").clicked().then(|| Family::Share.into());
        let close = ui.button("Cancel").clicked().then(|| Family::Close.into());
        [share, close].into_iter().flatten().collect()
    })
    .inner
}
