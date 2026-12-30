//! The dialog that gives an album, a keyword or a person another name, or a
//! keyword other words to be found by.

use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Button, Id, RichText, ScrollArea, TextEdit};

use super::{consume_enter, dialog_over, is_fresh, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::naming::{Msg as Name, Naming, What};
use crate::theme;

/// Room for a field of many lines.
const LINES: f32 = 240.0;

const WITHIN: &str = "A slash puts one within another: Holidays/Rome.";

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(naming) = &library.naming else {
        ui.data_mut(|data| data.remove::<()>(fresh()));
        return Vec::new();
    };
    let problem = naming.problem(library);
    dialog_over((ui, "naming"), (None, Name::Cancel.into()), |ui| {
        dialog(naming, problem.as_deref(), ui)
    })
}

/// What renaming a person does.
const PERSON: &str = "On every photo they are on. The name of someone else makes them one person.";

/// What a keyword's other words are for.
const WORDS: &str =
    "With commas between: sea, ocean, coast. Searching for one of them finds this keyword.";

/// The question, and what more there is to say.
fn asked(what: &What) -> (String, &'static str) {
    match what {
        What::Album(name) => (format!("Rename the album \u{201c}{name}\u{201d}"), WITHIN),
        What::Keyword(tag) => (format!("Rename the keyword \u{201c}{tag}\u{201d}"), WITHIN),
        What::Person(name) => (format!("Rename \u{201c}{name}\u{201d}"), PERSON),
        What::Words(tag) => (format!("Other words for \u{201c}{tag}\u{201d}"), WORDS),
    }
}

fn dialog(naming: &Naming, problem: Option<&str>, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_width(420.0);
    let (title, more) = asked(&naming.what);
    let title = ui.label(RichText::new(title).strong().size(16.0));
    let typed = typing(&naming.typed, title.id, ui);
    ui.label(muted(more));
    ui.label(RichText::new(problem.unwrap_or(" ")).color(theme::DANGER));
    let buttons = save_or_cancel(problem.is_none(), [Name::Confirm, Name::Cancel], ui);
    typed.into_iter().chain(buttons).collect()
}

/// The two ways out of a dialog, and what each sends; what is typed may
/// not do yet.
pub(super) fn save_or_cancel<M: Into<Msg>>(
    usable: bool,
    ways: [M; 2],
    ui: &mut egui::Ui,
) -> Option<Msg> {
    done_or_cancel(("Save", usable), ways, ui)
}

/// The same with another name for the first.
pub(super) fn done_or_cancel<M: Into<Msg>>(
    (name, usable): (&str, bool),
    [done, cancel]: [M; 2],
    ui: &mut egui::Ui,
) -> Option<Msg> {
    let buttons = ui.horizontal(|ui| {
        let clicked = ui.add_enabled(usable, Button::new(name)).clicked();
        let left = ui.button("Cancel").clicked();
        clicked.then_some(done).or_else(|| left.then_some(cancel))
    });
    buttons.inner.map(Into::into)
}

/// A field of many lines that scrolls, takes the keyboard at first, and
/// says what is typed. Enter starts a new line.
pub(super) fn lines(ui: &mut egui::Ui, id: Id, (typed, hint): (&str, &str)) -> Option<String> {
    let mut text = typed.to_owned();
    let field = TextEdit::multiline(&mut text).hint_text(hint).desired_rows(12);
    let list = ScrollArea::vertical().max_height(LINES).min_scrolled_height(LINES);
    let field = list.show(ui, |ui| ui.add(field.desired_width(f32::INFINITY))).inner;
    if is_fresh(ui, id) {
        field.request_focus();
    }
    field.changed().then_some(text)
}

/// The field, with all of it selected at first; Enter confirms.
fn typing(typed: &str, label: Id, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut text = typed.to_owned();
    let field = TextEdit::singleline(&mut text).desired_width(f32::INFINITY);
    let field = ui.add(field).labelled_by(label);
    if is_fresh(ui, fresh()) {
        select_all(ui, field.id, typed);
        field.request_focus();
    }
    let changed = field.changed().then_some(Name::Type(text));
    let entered = (field.lost_focus() && consume_enter(ui)).then_some(Name::Confirm);
    [changed, entered].into_iter().flatten().map(Msg::from).collect()
}

/// Where the dialog notes that it has taken the keyboard, so it does so
/// once each time it opens.
fn fresh() -> Id {
    Id::unique("naming-fresh")
}

/// Selects the whole of a field, so typing replaces it.
pub(super) fn select_all(ui: &egui::Ui, field: Id, text: &str) {
    let mut state = TextEditState::load(ui.ctx(), field).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), field);
}
