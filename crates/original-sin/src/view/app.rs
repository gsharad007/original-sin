//! The window: tabs along the top, a status line along the bottom, and the
//! chosen tab in between.

use eframe::egui::{self, Align, CentralPanel, Frame, Layout, Margin, Panel, RichText};

use super::library::muted;
use crate::app::{App, Msg, Tab, updates};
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

/// Draws the window and returns the messages the user's clicks give.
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
        let about = about(app, ui);
        ui.add_space(20.0);
        let picked: Vec<Msg> = Tab::ALL
            .into_iter()
            .filter(|&tab| {
                ui.selectable_label(app.tab == tab, RichText::new(tab_name(tab)).size(16.0))
                    .clicked()
            })
            .map(Msg::Tab)
            .collect();
        picked.into_iter().chain(about).chain(trailing(app, ui)).collect()
    })
    .inner
}

fn trailing(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    if app.tab == Tab::Import {
        ui.add_space(20.0);
        super::steps::progress(ui, &app.merge.screen);
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let newer = newer(app, ui);
        newer.or_else(|| place(app, ui))
    })
    .inner
}

/// The folder open, and the way out of a visit.
fn place(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    let root = app.library.root.as_ref()?;
    let leave = app.visiting.as_ref().and_then(|_| leave_visit(app, ui));
    let looking = if app.visiting.is_some() { "Looking at " } else { "" };
    ui.add(egui::Label::new(muted(format!("{looking}{}", root.display()))).truncate());
    leave
}

/// The app's name, which opens a menu with its version and whether to say
/// when a newer one is out.
fn about(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    let name = RichText::new(text::TITLE).heading().color(theme::ACCENT);
    let title = ui.add(egui::Label::new(name).sense(egui::Sense::click()));
    let shown = egui::Popup::menu(&title).show(|ui| {
        ui.label(format!("Version {}", updates::VERSION));
        let mut check = app.updates.check;
        let changed = ui.checkbox(&mut check, "Tell me when a newer version is out").changed();
        ui.label(muted("Asks GitHub once as the app opens. Nothing is installed by itself."));
        changed.then(|| updates::Msg::Check(check).into())
    });
    shown.and_then(|shown| shown.inner)
}

/// A newer version, when one is out: a button that opens its download page.
fn newer(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    let release = app.updates.newer.as_ref()?;
    let label = RichText::new(format!("Version {} is out", release.version)).color(theme::ACCENT);
    let button = ui.button(label).on_hover_text("Opens its download page");
    button.clicked().then(|| updates::Msg::Open.into())
}

/// The way out of a visit: back to the library, or choosing one when
/// there is none yet.
fn leave_visit(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    if app.library_root().is_some() {
        ui.button("Back to your library").clicked().then_some(Msg::LeaveVisit)
    } else {
        let choose = ui.button("Choose your library\u{2026}").clicked();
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
