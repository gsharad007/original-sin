use eframe::egui::{self, RichText, ScrollArea};

use super::widgets::{card, muted, primary};
use crate::model::{Finished, Msg, Summary};
use crate::text;
use crate::theme;

pub(super) fn show(finished: &Finished, ui: &mut egui::Ui) -> Vec<Msg> {
    card(ui, None, |ui| headline(ui, finished));
    let picked = actions(finished.summary().copied > 0, ui);
    failures(finished, ui);
    picked
}

/// How it went, the most pressing first: what came in and what did not.
fn headline(ui: &mut egui::Ui, finished: &Finished) {
    let summary = finished.summary();
    ui.label(RichText::new(title(finished, summary)).size(24.0).strong());
    let (copied, size) = (text::photos(summary.copied), text::human_bytes(summary.bytes));
    ui.label(format!("{copied} copied ({size})"));
    for missing in missing(finished, summary) {
        ui.label(RichText::new(missing).color(theme::DANGER));
    }
    side_notes(ui, summary);
    ui.label(muted(text::NOTHING_DELETED));
}

const fn title(finished: &Finished, summary: Summary) -> &'static str {
    match (summary.left_out, summary.failed + finished.unread) {
        (0, 0) => "All in.",
        (0, _) => "Done, with problems.",
        _ => "Not everything was copied.",
    }
}

/// What did not come into the library, and why.
fn missing(finished: &Finished, summary: Summary) -> impl Iterator<Item = String> {
    let some = |count: usize, what: &str| (count > 0).then(|| text::photos(count) + what);
    let failed = some(summary.failed, " failed");
    let unread = some(finished.unread, " could not be read");
    [text::left_out(summary), failed, unread].into_iter().flatten()
}

fn side_notes(ui: &mut egui::Ui, summary: Summary) {
    if let Some(brings) = text::brings(summary.brings) {
        ui.label(format!("{brings} added"));
    }
    if summary.details_kept > 0 {
        ui.label(muted(format!("{} {}", text::photos(summary.details_kept), text::DETAILS_KEPT)));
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
