pub mod app;
mod commands;
mod describe;
mod findings;
mod finished;
mod home;
mod keys;
mod library;
mod map;
mod narrow;
mod palette;
mod progress;
mod reach;
mod restore;
mod review;
mod setup;
mod sheet;
mod sources;
mod steps;
mod tasks;
mod widgets;

use eframe::egui::{self, Align, CentralPanel, Frame, Layout, Margin, Panel};

use crate::model::{Model, Msg, Screen};
use crate::theme;

const MAX_CONTENT_WIDTH: f32 = 1120.0;

/// Draws the merge's screen and returns the messages the user's clicks give.
pub fn view(model: &Model, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    Panel::top("steps").frame(Frame::new().inner_margin(Margin::symmetric(24, 14))).show(
        ui,
        |ui| {
            steps::show(ui, &model.screen);
        },
    );
    CentralPanel::default()
        .frame(Frame::new().fill(theme::PANEL).inner_margin(Margin::same(24)))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_max_width(MAX_CONTENT_WIDTH.min(ui.available_width()));
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    messages.extend(screen(&model.screen, ui));
                });
            });
        });
    messages
}

pub(crate) fn screen(screen: &Screen, ui: &mut egui::Ui) -> Vec<Msg> {
    match screen {
        Screen::Setup(setup) => setup::show(setup, ui),
        Screen::Scanning(scanning) => progress::scanning(scanning, ui),
        Screen::Findings(findings) => findings::show(findings, ui),
        Screen::Absolving(absolving) => progress::absolving(absolving, ui),
        Screen::Finished(finished) => finished::show(finished, ui),
    }
}
