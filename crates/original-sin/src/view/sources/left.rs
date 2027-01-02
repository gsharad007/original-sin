//! The files that did not come over from a phone, a camera or Google
//! Drive, named on every page of the import they are missing from.

use eframe::egui::{self, RichText, ScrollArea};

use crate::app::App;
use crate::app::library::backup::files;
use crate::theme;
use crate::view::library::fixed::ROW;
use crate::view::library::steady_menu;

/// Says how many are missing, if any, with a menu that names them.
pub(crate) fn left(app: &App, ui: &mut egui::Ui) {
    let Some((from, failed)) = app.left_behind() else { return };
    let missing = format!("{} did not come over from {from}.", files(failed.len()));
    ui.horizontal(|ui| {
        ui.label(RichText::new(missing).color(theme::DANGER));
        steady_menu(ui, "Which and why", |ui| named(failed, ui));
        ui.label(super::muted("Choose it again under Import to try once more."));
    });
}

fn named(failed: &[String], ui: &mut egui::Ui) {
    ScrollArea::vertical().max_height(320.0).show_rows(ui, ROW, failed.len(), |ui, range| {
        for file in failed.get(range).unwrap_or_default() {
            ui.label(file);
        }
    });
}
