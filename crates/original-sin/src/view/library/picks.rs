//! The dialog that takes in what people shown a gallery send back.

use eframe::egui::{self, Id, RichText};

use super::{dialog_over, muted, naming};
use crate::app::library::picks::{Msg as Pick, Picking};
use crate::app::{Msg, library::Library};
use crate::theme::DANGER;

const WHY: &str = "Paste the text they sent you. The photos they picked go in an album, and what \
    they say of a photo becomes its note.";

const HINT: &str = "Picks from Rome\n0001 a1b2c3d4e5 picked\n\u{2026}";

const WAYS: [Pick; 2] = [Pick::Confirm, Pick::Cancel];

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(picking) = &library.picking else {
        ui.data_mut(|data| data.remove::<()>(fresh()));
        return Vec::new();
    };
    // WHY: Enter starts a new line here, so it does not confirm as in other dialogs
    dialog_over((ui, "picks"), (None, Pick::Cancel.into()), |ui| dialog(picking, ui))
}

fn fresh() -> Id {
    Id::unique("picks")
}

fn dialog(picking: &Picking, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_width(460.0);
    ui.label(RichText::new("Take in picks").strong().size(16.0));
    ui.label(muted(WHY));
    let pasted = naming::lines(ui, fresh(), (&picking.text, HINT));
    let pasted = pasted.map(|text| Pick::Type(text).into()).into_iter();
    let said = picking.summary().map_or_else(problem, |said| muted(format!("{said:1}")));
    ui.label(said);
    pasted.chain(naming::save_or_cancel(!picking.is_empty(), WAYS, ui)).collect()
}

fn problem(why: &str) -> RichText {
    RichText::new(why).color(DANGER)
}
