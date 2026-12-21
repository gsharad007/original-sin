//! The dialogs that ask before photos move, are renamed or go to the trash.

use std::fmt::Write as _;

use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Button, Id, Modal, RichText, TextEdit};
use sin_catalog::naming::TOKENS;

use super::{consume_enter, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::organise::{Ask, Msg as Organise, Renaming};
use crate::theme;

/// How many new names the rename dialog shows before "and N more".
const PREVIEW: usize = 4;

/// The open dialog, if any.
pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    if library.organising.renaming.is_none() {
        ui.data_mut(|data| data.remove::<()>(fresh()));
    }
    if let Some(ask) = &library.organising.ask {
        return asking(ask, ui);
    }
    library
        .organising
        .renaming
        .as_ref()
        .map(|renaming| rename(library, renaming, ui))
        .unwrap_or_default()
}

/// A question with one button that does it and one that does not.
fn asking(ask: &Ask, ui: &egui::Ui) -> Vec<Msg> {
    let shown = Modal::new(Id::unique("organise-ask")).show(ui.ctx(), |ui| {
        ui.set_max_width(420.0);
        ui.label(RichText::new(&ask.question).strong().size(16.0));
        ui.label(muted(ask.detail));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let yes = ui.button(ask.action).clicked();
            (yes, ui.button("Cancel").clicked())
        })
        .inner
    });
    let (yes, no) = shown.inner;
    answer(yes || consume_enter(ui), no || shown.should_close())
}

fn answer(yes: bool, no: bool) -> Vec<Msg> {
    if no {
        vec![Organise::Cancel.into()]
    } else if yes {
        vec![Organise::Confirm.into()]
    } else {
        Vec::new()
    }
}

/// The rename dialog: a name pattern, what it gives, and why it cannot be
/// used when it cannot.
fn rename(library: &Library, renaming: &Renaming, ui: &egui::Ui) -> Vec<Msg> {
    let problem = library.rename_problem();
    let count = renaming.photos.len();
    let shown = Modal::new(Id::unique("organise-rename")).show(ui.ctx(), |ui| {
        ui.set_max_width(460.0);
        let title =
            if count == 1 { "Rename photo".to_owned() } else { format!("Rename {count} photos") };
        ui.label(RichText::new(title).strong().size(16.0));
        let mut picked = pattern(&renaming.template, ui);
        ui.label(muted(preview(library)));
        if let Some(problem) = &problem {
            ui.label(RichText::new(problem).color(theme::DANGER));
        }
        ui.add_space(10.0);
        picked.extend(rename_buttons(count, problem.is_none(), ui));
        picked
    });
    let close = shown.should_close();
    let mut picked = shown.inner;
    picked.extend(close.then(|| Organise::Cancel.into()));
    picked
}

/// "Rename 3", enabled when the names work, and Cancel.
fn rename_buttons(count: usize, usable: bool, ui: &mut egui::Ui) -> Vec<Msg> {
    let label = if count == 1 { "Rename".to_owned() } else { format!("Rename {count}") };
    let (yes, no) = ui
        .horizontal(|ui| {
            let yes = ui.add_enabled(usable, Button::new(label)).clicked();
            (yes, ui.button("Cancel").clicked())
        })
        .inner;
    answer(yes, no)
}

/// The name pattern field; Enter renames.
fn pattern(template: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut text = template.to_owned();
    let label = ui.label("New name");
    let field = TextEdit::singleline(&mut text).desired_width(f32::INFINITY);
    let typed = ui.add(field).labelled_by(label.id);
    if ui.data(|data| data.get_temp::<()>(fresh())).is_none() {
        ui.data_mut(|data| data.insert_temp(fresh(), ()));
        select_all(ui, typed.id, &text);
        typed.request_focus();
    }
    let entered = typed.lost_focus() && consume_enter(ui);
    ui.label(muted(format!("Use {}. The extension stays.", TOKENS.join(" "))));
    let mut picked: Vec<Msg> =
        typed.changed().then(|| Organise::Template(text).into()).into_iter().collect();
    picked.extend(entered.then(|| Organise::Confirm.into()));
    picked
}

/// Where the rename dialog notes that it has taken the keyboard, so it
/// does so once each time it opens.
fn fresh() -> Id {
    Id::unique("organise-rename-fresh")
}

/// Selects the whole name, so typing replaces it.
fn select_all(ui: &egui::Ui, field: Id, text: &str) {
    let mut state = TextEditState::load(ui.ctx(), field).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), field);
}

/// The first few new names, as "old becomes new" lines.
fn preview(library: &Library) -> String {
    let names = library.new_names();
    let name = |path: &std::path::Path| {
        path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    };
    let mut lines = names.iter().take(PREVIEW).fold(String::new(), |mut lines, (from, to)| {
        _ = writeln!(lines, "{} becomes {}", name(from), name(to));
        lines
    });
    if names.len() > PREVIEW {
        _ = write!(lines, "and {} more", names.len() - PREVIEW);
    }
    lines.trim_end().to_owned()
}
