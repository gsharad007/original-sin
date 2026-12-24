//! The dialog that lists the short codes for what is typed often.

use eframe::egui::{self, Id, RichText, ScrollArea, TextEdit};

use super::{dialog_over, is_fresh, muted, naming};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::codes::{Codes, Msg as Code};
use crate::theme;

const WHY: &str = "One a line: a code, a space, then what it stands for. Between equals signs, \
    as in =ak=, a code can be typed in captions, keywords, names and templates.";

/// The two ways out.
const WAYS: [Code; 2] = [Code::Confirm, Code::Cancel];

/// Room for the codes, which scroll if there are more.
const ROOM: f32 = 260.0;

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
    let typed = lines(typing, ui).into_iter();
    ui.label(said(&library.codes));
    typed.chain(naming::save_or_cancel(true, WAYS, ui)).collect()
}

fn lines(typing: &str, ui: &mut egui::Ui) -> Option<Msg> {
    let mut text = typing.to_owned();
    let field = TextEdit::multiline(&mut text).hint_text(HINT).desired_rows(12);
    let list = ScrollArea::vertical().max_height(ROOM).min_scrolled_height(ROOM);
    let field = list.show(ui, |ui| ui.add(field.desired_width(f32::INFINITY))).inner;
    if is_fresh(ui, fresh()) {
        field.request_focus();
    }
    field.changed().then(|| Code::Type(text).into())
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
