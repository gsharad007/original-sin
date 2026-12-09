//! The window: tabs along the top, a status line along the bottom, and the
//! chosen tab in between.

use eframe::egui::{self, Align, CentralPanel, Frame, Layout, Margin, Panel, RichText};

use super::library::muted;
use crate::app::{App, Msg, Tab};
use crate::gallery::Gallery;
use crate::model::Screen;
use crate::{text, theme};

const fn tab_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Library => "Library",
        Tab::Import => "Import",
        Tab::Map => "Map",
    }
}

pub fn show(app: &App, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    Panel::top("tabs").frame(Frame::new().inner_margin(Margin::symmetric(16, 10))).show(ui, |ui| {
        picked.extend(tabs(app, ui));
    });
    if super::tasks::wanted(&app.library) {
        Panel::bottom("status")
            .frame(Frame::new().inner_margin(Margin::symmetric(16, 6)))
            .show(ui, |ui| picked.extend(super::tasks::show(&app.library, ui)));
    }
    if app.tab != Tab::Import {
        picked.extend(dropped(ui));
    }
    CentralPanel::default().frame(Frame::new().fill(theme::PANEL)).show(ui, |ui| {
        picked.extend(match app.tab {
            Tab::Library => super::library::show(&app.library, gallery, ui),
            Tab::Import => import(app, ui),
            Tab::Map => super::map::show(app, gallery, ui),
        });
    });
    picked
}

fn tabs(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        ui.heading(RichText::new(text::TITLE).color(theme::ACCENT));
        ui.add_space(20.0);
        let picked: Vec<Msg> = Tab::ALL
            .into_iter()
            .filter(|&tab| {
                ui.selectable_label(app.tab == tab, RichText::new(tab_name(tab)).size(16.0))
                    .clicked()
            })
            .map(Msg::Tab)
            .collect();
        picked.into_iter().chain(trailing(app, ui)).collect()
    })
    .inner
}

fn trailing(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    if app.tab == Tab::Import {
        ui.add_space(20.0);
        super::steps::progress(ui, &app.merge.screen);
    }
    let root = app.library.root.as_ref()?;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let leave = app.visiting.as_ref().and_then(|_| leave_visit(app, ui));
        let looking = if app.visiting.is_some() { "Looking at " } else { "" };
        ui.add(egui::Label::new(muted(format!("{looking}{}", root.display()))).truncate());
        leave
    })
    .inner
}

/// The way out of a visit: back to the library, or choosing one when
/// there is none yet.
fn leave_visit(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    if app.library_root().is_some() {
        ui.button("Back to your library").clicked().then_some(Msg::LeaveVisit)
    } else {
        let choose = ui.button("Choose your library…").clicked();
        choose.then(|| crate::model::Msg::Browse(crate::model::Side::Library).into())
    }
}

/// A photo or folder dropped on the window, opened as a double-click would.
fn dropped(ui: &egui::Ui) -> Option<Msg> {
    let path = ui.input(|input| Some(input.raw.dropped_files.first()?.path().to_path_buf()))?;
    let folder = path.is_dir();
    Some(Msg::OpenPath(path, folder))
}

fn import(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
            if matches!(app.merge.screen, Screen::Setup(_)) {
                picked.extend(super::sources::show(app, ui));
                ui.add_space(8.0);
            }
            picked.extend(super::screen(&app.merge.screen, ui).into_iter().map(Msg::Merge));
        });
    });
    picked
}

#[cfg(test)]
mod tests;
