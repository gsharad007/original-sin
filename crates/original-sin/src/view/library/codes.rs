//! The dialog that lists the short codes for what is typed often.

use eframe::egui::{self, Id, RichText};

use super::{dialog_over, muted, naming};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::codes::{Codes, Msg as Code};
use crate::theme;

const WHY: &str = "One a line: a code, a space, then what it stands for. Between equals signs, \
    as in =ak=, a code can be typed in captions, keywords, names and templates.";

/// The two ways out.
const WAYS: [Code; 2] = [Code::Confirm, Code::Cancel];

const HINT: &str = "ak Ada King\nnyc Places/New York";

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(typing) = &library.codes.typing else {
        ui.data_mut(|data| data.remove::<()>(fresh()));
        return Vec::new();
    };
    // WHY: Enter starts a new line here, so it does not confirm as in other dialogs
    dialog_over((ui, "codes"), (None, Code::Cancel.into()), |ui| dialog(library, typing, ui))
}

fn fresh() -> Id {
    Id::unique("codes")
}

fn dialog(library: &Library, typing: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_width(460.0);
    ui.label(RichText::new("Short codes").strong().size(16.0));
    ui.label(muted(WHY));
    let typed = naming::lines(ui, fresh(), (typing, HINT));
    let typed = typed.map(|text| Code::Type(text).into()).into_iter();
    ui.label(said(&library.codes));
    typed.chain(naming::save_or_cancel(true, WAYS, ui)).collect()
}

/// How many there are, or a line that says nothing.
fn said(codes: &Codes) -> RichText {
    match codes.typed() {
        (_, Some(line)) => RichText::new(format!("\u{201c}{line}\u{201d} stands for nothing yet."))
            .color(theme::DANGER),
        (1, None) => muted("1 code"),
        (count, None) => muted(format!("{count} codes")),
    }
}
