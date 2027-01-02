//! The dialog for sharing an album with family: their email addresses, and
//! whether they may add photos of their own.

use eframe::egui::{self, Id, RichText, TextEdit};

use super::naming::done_or_cancel;
use super::{dialog_over, is_fresh, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::family::{Asking, Msg as Family};
use crate::theme;

/// What the addresses field is called.
const ADDRESSES: &str = "Their email addresses, separated by commas";

const HOW: &str = "A folder of copies, made as the export settings say, is put in your Google Drive and shared \
        with them; Google emails each of them a link. Update shared albums sends what changed and \
        brings in what they added, into the library's Shared albums folder.";

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(album) = library.sharing.album.as_deref() else {
        ui.data_mut(|data| data.remove::<()>(fresh()));
        return Vec::new();
    };
    let ends = (None, Family::Close.into());
    dialog_over((ui, "family"), ends, |ui| dialog(album, &library.sharing, ui))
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
    ui.label(muted(HOW));
    ui.add_space(10.0);
    picked.extend(ends(asking, ui));
    picked
}

/// What is not right yet, and the ways out.
fn ends(asking: &Asking, ui: &mut egui::Ui) -> Option<Msg> {
    let problem = asking.problem();
    let why = RichText::new(problem.as_deref().unwrap_or(" "));
    // WHY: an empty field is no mistake yet
    let is_wrong = !asking.people.trim().is_empty();
    ui.label(why.color(if is_wrong { theme::DANGER } else { theme::MUTED }));
    let share = ("Share", problem.is_none());
    done_or_cancel(share, [Family::Share, Family::Close], ui)
}

/// The addresses, as written.
fn people(asking: &Asking, ui: &mut egui::Ui) -> Vec<Msg> {
    let label = ui.label(ADDRESSES);
    let mut people = asking.people.clone();
    let written = TextEdit::multiline(&mut people).desired_rows(2).hint_text("ann@example.com");
    let typed = ui.add(written.desired_width(f32::INFINITY)).labelled_by(label.id);
    if is_fresh(ui, fresh()) {
        typed.request_focus();
    }
    typed.changed().then(|| Family::People(people).into()).into_iter().collect()
}

/// Where the dialog notes that it has taken the keyboard, so it does so
/// once each time it opens.
fn fresh() -> Id {
    Id::unique("family-sharing-fresh")
}
