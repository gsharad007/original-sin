use eframe::egui::{self, RichText};

use crate::model::Screen;
use crate::text;
use crate::theme;

const fn current(screen: &Screen) -> usize {
    match screen {
        Screen::Setup(_) => 0,
        Screen::Scanning(_) => 1,
        Screen::Findings(_) => 2,
        Screen::Absolving(_) | Screen::Finished(_) => 3,
    }
}

pub(super) fn show(ui: &mut egui::Ui, screen: &Screen) {
    ui.horizontal(|ui| {
        ui.heading(RichText::new(text::TITLE).color(theme::ACCENT));
        ui.add_space(24.0);
        progress(ui, screen);
    });
}

/// The four steps of an import, the current one stressed.
pub(super) fn progress(ui: &mut egui::Ui, screen: &Screen) {
    for (index, name) in text::STEPS.iter().enumerate() {
        let label = RichText::new(format!("{}  {name}", index + 1));
        let label =
            if index == current(screen) { label.strong() } else { label.color(theme::MUTED) };
        ui.label(label);
    }
}
