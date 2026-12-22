//! The window: tabs along the top, a status line along the bottom, and the
//! chosen tab in between.

use eframe::egui::{self, Align, CentralPanel, Frame, Layout, Margin, Panel, RichText};

use super::library::muted;
use crate::app::library::Status;
use crate::app::{App, Msg, Tab, updates};
use crate::gallery::Gallery;
use crate::model::{self as merge, Screen};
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
    let mut picked: Vec<Msg> = super::palette::opened(app, ui).into_iter().collect();
    picked.extend(super::palette::show(app, ui));
    if !is_viewing(app) {
        let slim = Frame::new().inner_margin(Margin::symmetric(16, 8));
        picked.extend(Panel::top("tabs").frame(slim).show(ui, |ui| tabs(app, ui)).inner);
    }
    if super::tasks::wanted(&app.library) {
        Panel::bottom("status")
            .frame(Frame::new().inner_margin(Margin::symmetric(16, 6)))
            .show(ui, |ui| picked.extend(super::tasks::show(&app.library, ui)));
    }
    if app.tab != Tab::Import {
        picked.extend(dropped(app, ui));
    }
    CentralPanel::default().frame(Frame::new().fill(theme::PANEL)).show(ui, |ui| {
        picked.extend(tab(app, gallery, ui));
    });
    picked
}

/// Whether one photo has the window to itself, without the tabs.
fn is_viewing(app: &App) -> bool {
    app.tab == Tab::Library && app.library.is_open() && app.library.viewer.is_some()
}

fn tab(app: &App, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    match app.tab {
        Tab::Library if app.library.status == Status::Closed => {
            super::library::closed(app.pictures.as_deref(), ui)
        }
        Tab::Library => super::library::show(&app.library, gallery, ui),
        Tab::Import => import(app, ui),
        Tab::Map => super::map::show(app, gallery, ui),
    }
}

fn tabs(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let about = about(app, ui);
        ui.add_space(12.0);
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

/// The right of the top bar: how far an import is, or else search and the
/// tools, which are about the photos shown on the grid and the map alike.
fn trailing(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    if app.tab == Tab::Import {
        ui.add_space(20.0);
        super::steps::progress(ui, &app.merge.screen);
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let mut picked: Vec<Msg> = newer(app, ui).into_iter().collect();
        picked.extend(place(app, ui));
        if app.tab != Tab::Import && app.library.is_open() {
            picked.extend(super::library::toolbar::bar(&app.library, ui));
        }
        picked
    })
    .inner
}

/// While looking at a folder that is not the library: which, and the way
/// out.
fn place(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    let folder = app.visiting.as_ref()?;
    let leave = leave_visit(app, ui);
    ui.label(muted(format!("Looking at {}", folder.display())));
    leave
}

/// The app's name, which opens a menu with the library's folder, the way
/// to another, its version and whether to say when a newer one is out.
fn about(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let name = RichText::new(text::TITLE).heading().color(theme::ACCENT);
    let title = ui.add(egui::Label::new(name).sense(egui::Sense::click()));
    let shown = egui::Popup::menu(&title).show(|ui| {
        let mut picked = home(app, ui);
        ui.label(format!("Version {}", updates::VERSION));
        let mut check = app.updates.check;
        let changed = ui.checkbox(&mut check, "Tell me when a newer version is out").changed();
        ui.label(muted("Asks GitHub once as the app opens. Nothing is installed by itself."));
        picked.extend(changed.then(|| updates::Msg::Check(check).into()));
        picked
    });
    shown.map(|shown| shown.inner).unwrap_or_default()
}

/// The library's folder, and the way to open another.
fn home(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(root) = app.library_root() else { return Vec::new() };
    ui.label(muted(root.display().to_string()));
    let busy = !matches!(app.merge.screen, Screen::Setup(_) | Screen::Finished(_));
    let other = ui.add_enabled(!busy, egui::Button::new("Open another library\u{2026}"));
    let other = other.on_disabled_hover_text("Finish the import first").clicked();
    ui.separator();
    if !other {
        return Vec::new();
    }
    [merge::Msg::Restart, merge::Msg::Browse(merge::Side::Library)].map(Msg::Merge).into()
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

/// A photo or folder dropped on the window, opened as a double-click
/// would; the first folder dropped, before there is a library, becomes it.
fn dropped(app: &App, ui: &egui::Ui) -> Option<Msg> {
    let path = ui.input(|input| Some(input.raw.dropped_files.first()?.path().to_path_buf()))?;
    let folder = path.is_dir();
    if folder && app.library_root().is_none() && app.visiting.is_none() {
        return Some(merge::Msg::Picked(merge::Side::Library, path).into());
    }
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
