//! The window: tabs along the top, a status line along the bottom, and the
//! chosen tab in between.

use eframe::egui::{
    self, Align, CentralPanel, Frame, Key, Layout, Margin, Modifiers, Panel, RichText,
};

use super::library::fixed::pane;
use super::library::{bar, muted};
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
    super::reach::install(ui.ctx());
    let mut picked: Vec<Msg> = super::palette::opened(app, ui).into_iter().collect();
    picked.extend(super::sheet::turned(app, ui));
    picked.extend(gone_to(ui));
    picked.extend(super::palette::show(app, ui));
    picked.extend(super::sheet::show(app, ui));
    picked.extend(bar(Panel::top("tabs"), ui, |ui| tabs(app, ui)));
    picked.extend(bar(Panel::bottom("status"), ui, |ui| status(app, ui)));
    if app.tab != Tab::Import {
        picked.extend(dropped(app, ui));
    }
    CentralPanel::default().frame(Frame::new().fill(theme::PANEL)).show(ui, |ui| {
        picked.extend(tab(app, gallery, ui));
    });
    picked
}

/// Ctrl with 1, 2 or 3 goes to a tab.
fn gone_to(ui: &egui::Ui) -> Option<Msg> {
    let keys = [Key::Num1, Key::Num2, Key::Num3].into_iter().zip(Tab::ALL);
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
    keys.into_iter().find(|&(key, _)| pressed(key)).map(|(_, tab)| Msg::Tab(tab))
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

/// The app's name, the tabs, then search and the tools, which are about
/// the photos shown on the grid and the map alike.
fn tabs(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let row = |ui: &mut egui::Ui| {
        let mut picked = about(app, ui);
        let named = |tab: &Tab| ui.selectable_label(app.tab == *tab, tab_name(*tab)).clicked();
        picked.extend(Tab::ALL.into_iter().filter(named).map(Msg::Tab));
        let usable = app.tab != Tab::Import && app.library.is_open();
        let right = Layout::right_to_left(Align::Center);
        let tools = |ui: &mut egui::Ui| super::library::toolbar::bar(&app.library, ui);
        picked.extend(ui.with_layout(right, |ui| ui.add_enabled_ui(usable, tools).inner).inner);
        picked
    };
    ui.horizontal_centered(row).inner
}

/// The line at the foot of the window: the work under way at the left, and
/// at the right end a newer version or the way out of a visit.
fn status(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let row = |ui: &mut egui::Ui| {
        let mut picked = super::tasks::work(&app.library, ui);
        let ends = |ui: &mut egui::Ui| {
            picked.extend(newer(app, ui));
            picked.extend(place(app, ui));
            let rest = Layout::left_to_right(Align::Center);
            picked.extend(ui.with_layout(rest, |ui| super::tasks::notice(&app.library, ui)).inner);
        };
        ui.with_layout(Layout::right_to_left(Align::Center), ends);
        picked
    };
    ui.horizontal_centered(row).inner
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
    let name = RichText::new(text::TITLE).strong().color(theme::ACCENT);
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

/// The steps of an import where the other tabs say what is shown, and the
/// step itself below. What can grow is last, so that it moves nothing.
fn import(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let steps = |ui: &mut egui::Ui| super::steps::progress(ui, &app.merge.screen);
    bar(Panel::top("steps"), ui, |ui| ui.horizontal_centered(steps));
    let page = Frame::new().inner_margin(Margin::same(10));
    let shown = pane("import").show(ui, |ui| page.show(ui, |ui| step(app, ui)).inner);
    shown.inner
}

fn step(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let setting_up = matches!(app.merge.screen, Screen::Setup(_));
    let mut picked = Vec::new();
    if setting_up {
        picked.extend(super::sources::show(app, ui));
    }
    picked.extend(super::screen(&app.merge.screen, ui).into_iter().map(Msg::Merge));
    if setting_up {
        picked.extend(super::sources::online(&app.drive, ui));
    }
    picked
}

#[cfg(test)]
mod tests;
