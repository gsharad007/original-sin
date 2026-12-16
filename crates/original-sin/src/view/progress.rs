use eframe::egui::{self, ProgressBar, RichText};
use sin_engine::Progress;

use super::widgets::{card, muted};
use crate::model::{Absolving, Msg, Scanning};
use crate::text;

pub(super) fn scanning(scanning: &Scanning, ui: &mut egui::Ui) -> Vec<Msg> {
    meter(ui, scanning.progress, scanning.cancelling)
}

pub(super) fn absolving(absolving: &Absolving, ui: &mut egui::Ui) -> Vec<Msg> {
    meter(ui, absolving.progress, absolving.cancelling)
}

fn meter(ui: &mut egui::Ui, progress: Option<Progress>, cancelling: bool) -> Vec<Msg> {
    card(ui, None, |ui| {
        let phase = progress.map_or("Starting", |p| text::phase_name(p.phase));
        ui.label(RichText::new(phase).heading());
        let (done, total) = progress.map_or((0, 0), |p| (p.done, p.total));
        ui.add(ProgressBar::new(ratio(done, total)).show_percentage().animate(total == 0));
        ui.label(muted(format!("{done} of {total}")));
        let label = if cancelling { text::CANCELLING } else { text::CANCEL };
        ui.add_enabled(!cancelling, egui::Button::new(label))
            .clicked()
            .then_some(Msg::CancelRequested)
    })
    .inner
    .into_iter()
    .collect()
}

#[expect(clippy::cast_precision_loss, reason = "display-only fraction")]
fn ratio(done: usize, total: usize) -> f32 {
    if total == 0 { 0.0 } else { done as f32 / total as f32 }
}
