//! The dialog that asks when someone was born and who their relatives are.

use eframe::egui::{self, Id, RichText, TextEdit};
use sin_catalog::Relatives;

use super::naming::save_or_cancel;
use super::{dialog_over, is_fresh, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::relatives::{Msg as Relate, Relating};
use crate::theme;

/// What the answers are for.
const WHY: &str = "Photos then say how old they are, and a search such as children:Ada, \
    siblings:Ada or family:Ada finds the others.";

const NAMES: &str = "Names, with commas between";

/// A field's label, what it holds, and what it may hold.
type Asked<'a> = (&'static str, &'a mut String, &'static str);

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(relating) = &library.relating else {
        ui.data_mut(|data| data.remove::<()>(fresh()));
        return Vec::new();
    };
    let ways = (Some(Relate::Confirm.into()), Relate::Cancel.into());
    dialog_over((ui, "relatives"), ways, |ui| dialog(library, relating, ui))
}

fn fresh() -> Id {
    Id::unique("relating")
}

fn dialog(library: &Library, relating: &Relating, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_width(460.0);
    ui.label(RichText::new(format!("The family of {}", relating.name)).strong().size(16.0));
    ui.label(muted(WHY));
    let typed = fields(&relating.typed, ui);
    follow(library, &relating.name, ui);
    said(relating, &relating.unseen(library), ui);
    let ways = [Relate::Confirm, Relate::Cancel];
    typed.into_iter().chain(save_or_cancel(relating.problem().is_none(), ways, ui)).collect()
}

/// The relatives that follow from what is kept.
fn follow(library: &Library, name: &str, ui: &mut egui::Ui) {
    for (label, names) in library.catalog.albums.follows(name) {
        ui.label(muted(format!("{label}: {names}")));
    }
}

/// Why what is typed will not do, else who may be misspelt; a line even
/// when there is nothing to say, so the buttons stay where they are.
fn said(relating: &Relating, unseen: &[&str], ui: &mut egui::Ui) {
    let line = match (relating.problem(), unseen) {
        (Some(problem), _) => RichText::new(problem).color(theme::DANGER),
        (None, []) => RichText::new(" "),
        (None, unseen) => muted(format!("On no photo yet: {}", unseen.join(", "))),
    };
    ui.label(line);
}

fn fields(relatives: &Relatives, ui: &mut egui::Ui) -> Option<Msg> {
    let mut typed = relatives.clone();
    egui::Grid::new("relatives").num_columns(2).show(ui, |ui| {
        birthday(&mut typed.born, ui);
        field(ui, ("Parents", &mut typed.parents, NAMES));
        field(ui, ("Partner", &mut typed.partners, NAMES));
        field(ui, ("Children", &mut typed.children, NAMES));
    });
    (typed != *relatives).then(|| Relate::Type(typed).into())
}

/// When they were born, which takes the keyboard at first.
fn birthday(born: &mut String, ui: &mut egui::Ui) {
    let field = field(ui, ("Born", born, "1987-06-14, June 1987 or 1987"));
    if is_fresh(ui, fresh()) {
        field.request_focus();
    }
}

fn field(ui: &mut egui::Ui, (label, text, hint): Asked<'_>) -> egui::Response {
    let label = ui.label(label).id;
    let field = TextEdit::singleline(text).hint_text(hint).desired_width(360.0);
    let field = ui.add(field).labelled_by(label);
    ui.end_row();
    field
}
