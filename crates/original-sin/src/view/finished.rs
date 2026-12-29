use eframe::egui::{self, RichText, ScrollArea};

use super::widgets::{card, muted, primary};
use crate::model::{Finished, Msg, Summary};
use crate::text;
use crate::theme;

pub(super) fn show(finished: &Finished, ui: &mut egui::Ui) -> Vec<Msg> {
    card(ui, None, |ui| headline(ui, finished.summary()));
    let picked = actions(finished.summary().copied > 0, ui);
    failures(finished, ui);
    picked
}

fn headline(ui: &mut egui::Ui, summary: Summary) {
    let title = if summary.failed == 0 { "All in." } else { "Done, with problems." };
    ui.label(RichText::new(title).size(24.0).strong());
    ui.label(muted(text::NOTHING_DELETED));
    ui.label(format!(
        "{} copied ({})",
        text::photos(summary.copied),
        text::human_bytes(summary.bytes)
    ));
    side_notes(ui, summary);
    if summary.failed > 0 {
        ui.label(
            RichText::new(format!("{} failed", text::photos(summary.failed))).color(theme::DANGER),
        );
    }
}

fn side_notes(ui: &mut egui::Ui, summary: Summary) {
    if let Some(brings) = text::brings(summary.brings) {
        ui.label(format!("{brings} added"));
    }
    if summary.details_kept > 0 {
        ui.label(muted(format!("{} {}", text::photos(summary.details_kept), text::DETAILS_KEPT)));
    }
    if summary.left_out > 0 {
        let why = if summary.full { "the disk is full" } else { "the run was cancelled" };
        ui.label(muted(format!("{} not copied because {why}", text::photos(summary.left_out))));
    }
}

fn failures(finished: &Finished, ui: &mut egui::Ui) {
    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        for outcome in finished.outcomes.iter().filter(|o| o.result.is_err()) {
            let reason = outcome.result.as_ref().err().map(ToString::to_string).unwrap_or_default();
            ui.label(format!("{}: {reason}", outcome.job.from.display()));
        }
    });
}

fn actions(copied: bool, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let show = primary(ui, text::SHOW_NEW, copied).clicked();
        let more = ui.button(text::SCAN_AGAIN).clicked().then_some(Msg::Restart);
        let open = ui.button(text::OPEN_LIBRARY).clicked().then_some(Msg::OpenLibrary);
        let export = ui.button(text::EXPORT).clicked().then_some(Msg::ExportReport);
        [show.then_some(Msg::ShowNew), more, open, export].into_iter().flatten().collect()
    })
    .inner
}
