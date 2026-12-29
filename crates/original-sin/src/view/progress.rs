use eframe::egui::{self, ProgressBar, RichText};

use super::widgets::{card, muted};
use crate::model::{Absolving, Msg, Scanning, UnderWay};
use crate::text;
use sin_cast::NearestFrom;

pub(super) fn scanning(scanning: &Scanning, ui: &mut egui::Ui) -> Vec<Msg> {
    meter(ui, scanning.under_way)
}

pub(super) fn absolving(absolving: &Absolving, ui: &mut egui::Ui) -> Vec<Msg> {
    meter(ui, absolving.under_way)
}

fn meter(ui: &mut egui::Ui, UnderWay { progress, cancelling }: UnderWay) -> Vec<Msg> {
    card(ui, None, |ui| {
        let phase = progress.map_or("Starting", |p| text::phase_name(p.phase));
        ui.label(RichText::new(phase).heading());
        let (done, total) = progress.map_or((0, 0), |p| (p.done, p.total));
        ui.add(ProgressBar::new(ratio(done, total)).show_percentage().animate(total == 0));
        ui.label(muted(format!("{done} of {total}")));
        let label = if cancelling { text::CANCELLING } else { text::CANCEL };
        ui.add_enabled(!cancelling, egui::Button::new(label).min_size(egui::vec2(120.0, 0.0)))
            .clicked()
            .then_some(Msg::CancelRequested)
    })
    .inner
    .into_iter()
    .collect()
}

fn ratio(done: usize, total: usize) -> f32 {
    if total == 0 { 0.0 } else { f32::nearest_from(done) / f32::nearest_from(total) }
}
