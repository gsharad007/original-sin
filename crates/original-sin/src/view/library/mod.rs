//! The Library tab: collections, grid and info panel, or the viewer.

mod about;
mod asking;
mod badges;
mod chosen;
mod chrome;
mod codes;
mod collage;
pub(crate) mod collections;
mod copies;
mod crop;
mod details;
mod faces;
mod family;
pub(crate) mod fixed;
pub(crate) mod found;
mod grid;
mod growing;
mod heading;
mod info;
mod keys;
mod layout;
mod listing;
mod menu;
mod movie;
mod naming;
mod nothing;
mod organise;
mod picks;
mod picture;
mod print;
mod relatives;
mod remake;
mod retouch;
mod searching;
mod sidebar;
mod sorting;
mod strip;
mod tagging;
mod thrown;
mod tile;
pub(crate) mod toolbar;
mod video;
mod viewer;

use std::path::Path;

use eframe::egui::containers::menu::{self as menus, MenuButton, MenuConfig, SubMenuButton};
use eframe::egui::{
    self, CentralPanel, Frame, Id, Margin, Modal, Panel, PopupCloseBehavior, ProgressBar, RichText,
    TextEdit,
};

use crate::app::Msg;
use crate::app::library::{Field, Library, Status, edit, load};
use crate::app::restore;
use crate::app::tasks::{self, Kind, Task};
use crate::gallery::Gallery;
use crate::model::{self as merge, Side};
use crate::view::reach;
use crate::view::widgets::primary;
use crate::{text, theme};
use sin_cast::NearestFrom;

pub(crate) fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(theme::MUTED)
}

/// Whether Enter was pressed, taking it so the grid does not also open the
/// focused photo with it.
pub(crate) fn consume_enter(ui: &egui::Ui) -> bool {
    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
}

/// Whether a dialog's field, noted under `id`, is shown for the first time
/// since the dialog opened, to take the keyboard once.
pub(super) fn is_fresh(ui: &egui::Ui, id: Id) -> bool {
    ui.data_mut(|data| {
        let fresh = data.get_temp::<()>(id).is_none();
        data.insert_temp(id, ());
        fresh
    })
}

/// Whether what has the keyboard in a dialog does something of its own on
/// Enter, as a button does.
fn takes_enter(ui: &egui::Ui) -> bool {
    let focused = ui.memory(egui::Memory::focused);
    let focused = focused.and_then(|id| ui.ctx().read_response(id));
    focused.is_some_and(|response| {
        let is_in_front = ui.memory(|memory| memory.allows_interaction(response.layer_id));
        is_in_front && response.sense.senses_click()
    })
}

/// A dialog over the window: what it picks, then `enter` if Enter is
/// pressed, there is one and no button takes it, then `close` if it was
/// closed.
pub(super) fn dialog_over(
    (ui, id): (&egui::Ui, &str),
    (enter, close): (Option<Msg>, Msg),
    dialog: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    let shown = Modal::new(Id::unique(id)).show(ui.ctx(), dialog);
    let closed = shown.should_close();
    let mut picked = shown.inner;
    let is_ours = !takes_enter(ui);
    picked.extend(enter.filter(|_| consume_enter(ui) && is_ours));
    picked.extend(closed.then_some(close));
    picked
}

/// A row of buttons, and what each clicked one sends.
pub(super) fn button_row<'a>(
    ui: &mut egui::Ui,
    row: impl IntoIterator<Item = (&'a str, Msg)>,
) -> Vec<Msg> {
    ui.horizontal(|ui| {
        row.into_iter()
            .filter_map(|(label, msg)| ui.button(label).clicked().then_some(msg))
            .collect()
    })
    .inner
}

/// Whole seconds as minutes and seconds.
pub(super) fn minutes(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// A menu that stays open while the fields, switches and sliders in it are
/// used, until something in it calls `Ui::close` or a click falls outside.
pub(crate) fn steady_menu<R>(
    ui: &mut egui::Ui,
    label: &str,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let steady = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let shown = if menus::is_in_menu(ui) {
        SubMenuButton::new(label).config(steady).ui(ui, contents).1
    } else {
        MenuButton::new(label).config(steady).ui(ui, contents).1
    };
    shown.map(|shown| shown.inner)
}

/// Closes the menu these came from once what was typed in it is entered.
fn close_once_done(picked: &[Msg], ui: &egui::Ui) {
    let entered = |msg: &Msg| {
        matches!(msg, Msg::Library(crate::app::library::Msg::Edit(edit::Msg::Commit(_))))
    };
    if picked.iter().any(entered) {
        ui.close();
    }
}

/// A one-line text field bound to a draft; Enter commits it.
pub(crate) fn field(library: &Library, ui: &mut egui::Ui, field: Field, hint: &str) -> Vec<Msg> {
    let id = ui.next_auto_id();
    field_at(library, ui, (field, id, hint)).0
}

/// The same field, known by `id`, and how it was used.
fn field_at(
    library: &Library,
    ui: &mut egui::Ui,
    (field, id, hint): (Field, Id, &str),
) -> (Vec<Msg>, egui::Response) {
    let mut text = library.draft(field).to_owned();
    let edit = TextEdit::singleline(&mut text).id(id).hint_text(hint);
    let typed = ui.add(edit.desired_width(f32::INFINITY));
    let entered = typed.lost_focus() && consume_enter(ui);
    let mut picked: Vec<Msg> =
        typed.changed().then(|| edit::Msg::Draft(field, text).into()).into_iter().collect();
    picked.extend(entered.then(|| edit::Msg::Commit(field).into()));
    (picked, typed)
}

pub(crate) fn show(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    match &library.status {
        Status::Closed => Vec::new(),
        Status::Opening => opening(library.tasks.get(Kind::Open), ui).into_iter().collect(),
        Status::Failed(why) => failed(why, ui),
        Status::Open => {
            let mut picked = framed(library, gallery, ui);
            picked.extend(dialogs(library, ui));
            picked
        }
    }
}

/// The dialogs over the library, when one is open.
fn dialogs(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let mut picked = organise::show(library, ui);
    picked.extend(sorting::summary(library, ui));
    picked.extend(print::show(library, ui));
    picked.extend(collage::show(library, ui));
    picked.extend(movie::show(library, ui));
    picked.extend(growing::show(library, ui));
    picked.extend(family::show(library, ui));
    picked.extend(naming::show(library, ui));
    picked.extend(relatives::show(library, ui));
    picked.extend(codes::show(library, ui));
    picked.extend(picks::show(library, ui));
    picked.extend(remake::show(library, ui));
    picked
}

/// The first screen: choosing the folder that holds the photos, or taking
/// the computer's own pictures folder with one click.
pub(crate) fn closed(pictures: Option<&Path>, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 4.0);
        ui.label(RichText::new("Where are your photos?").size(26.0).strong());
        ui.add_space(4.0);
        ui.label(muted(WELCOME));
        ui.add_space(16.0);
        let choose = if pictures.is_some() { "Choose another folder\u{2026}" } else { CHOOSE };
        let own = pictures.and_then(|folder| pictures_button(folder, ui));
        let clicked = if pictures.is_some() {
            ui.button(choose).clicked()
        } else {
            primary(ui, choose, true).clicked()
        };
        ui.label(muted("or drop a folder here").small());
        let restore = restoring(ui);
        own.or(restore).or_else(|| clicked.then(|| merge::Msg::Browse(Side::Library).into()))
    })
    .inner
    .into_iter()
    .collect()
}

/// The way to a library that is lost, or not yet on this computer.
fn restoring(ui: &mut egui::Ui) -> Option<Msg> {
    ui.add_space(16.0);
    ui.button("Restore from a backup\u{2026}").clicked().then(|| restore::Msg::Open.into())
}

const CHOOSE: &str = "Choose library folder\u{2026}";
const WELCOME: &str = "Your photos stay where they are. Stars, tags and captions go into small \
                        files beside them.";

fn pictures_button(folder: &Path, ui: &mut egui::Ui) -> Option<Msg> {
    let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy();
    let button = primary(ui, &format!("Use my {name} folder"), true);
    let clicked = button.on_hover_text(folder.display().to_string()).clicked();
    clicked.then(|| merge::Msg::Picked(Side::Library, folder.to_path_buf()).into())
}

/// How far reading the library has got, and a way to stop it, which leads
/// to choosing another folder.
fn opening(task: Option<&Task>, ui: &mut egui::Ui) -> Option<Msg> {
    let (done, total) = task.map_or((0, 0), |task| (task.done, task.total));
    let stopping = task.is_some_and(|task| task.stopping);
    let stop = ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.heading("Opening your library");
        let fraction =
            if total == 0 { 0.0 } else { f32::nearest_from(done) / f32::nearest_from(total) };
        ui.add(
            ProgressBar::new(fraction).show_percentage().animate(total == 0).desired_width(360.0),
        );
        ui.label(muted(format!("{} of {} files", text::count(done), text::count(total))));
        ui.add_space(8.0);
        let label = if stopping { "Stopping\u{2026}" } else { "Stop" };
        ui.add_enabled(!stopping, egui::Button::new(label)).clicked()
    });
    stop.inner.then(|| tasks::Msg::Stop(Kind::Open).into())
}

/// Why the library is not open; one the user stopped is no fault.
fn unopened(why: &str) -> RichText {
    if why == load::STOPPED {
        return muted("Reading the library was stopped.");
    }
    RichText::new(format!("Could not open the library: {why}")).color(theme::DANGER)
}

fn failed(why: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.label(unopened(why));
        let again = ui.button("Try again").clicked().then(|| load::Msg::Reload.into());
        let other = ui
            .button("Choose another folder\u{2026}")
            .clicked()
            .then(|| [merge::Msg::Restart, merge::Msg::Browse(Side::Library)].map(Msg::from));
        again.into_iter().chain(other.into_iter().flatten()).chain(restoring(ui)).collect()
    })
    .inner
}

/// A bar across the window, always of one height.
pub(crate) fn bar<R>(panel: Panel, ui: &mut egui::Ui, show: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let slim = Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(8, 2));
    let shown = panel.resizable(false).exact_size(fixed::BAR + 4.0).frame(slim).show(ui, show);
    reach::panel(ui, &shown.response);
    shown.inner
}

/// A side panel in the panel colour, always of one width: what is too wide
/// for it is cut off.
fn side(
    (panel, width): (Panel, f32),
    ui: &mut egui::Ui,
    show: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    let frame = Frame::new().fill(theme::PANEL).inner_margin(Margin::same(6));
    let shown = panel
        .resizable(false)
        .exact_size(width)
        .frame(frame)
        .show(ui, |ui| fixed::within(ui, show));
    reach::panel(ui, &shown.response);
    shown.inner
}

/// The one frame the grid and the viewer share: a row above, the bar of
/// what is done to photos below, a panel at each side, and the photos.
fn framed(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = bar(Panel::top("heading"), ui, |ui| heading::show(library, ui));
    picked.extend(bar(Panel::bottom("chosen"), ui, |ui| chosen::show(library, ui)));
    if library.looks.collections {
        let panel = (Panel::left("collections"), fixed::LEFT);
        picked.extend(side(panel, ui, |ui| sidebar::show(library, ui)));
    }
    let editing = library.retouch.open && library.viewer.is_some();
    if editing || library.looks.info {
        let panel = (Panel::right("info"), fixed::RIGHT);
        let show = if editing { retouch::show } else { info::show };
        picked.extend(side(panel, ui, |ui| show(library, ui)));
    }
    picked.extend(photos(library, gallery, ui));
    picked
}

/// The grid, or one photo in its place.
fn photos(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    reach::photos(ui);
    let edge = Frame::new().inner_margin(Margin::same(4));
    let Some(view) = &library.viewer else {
        let grid = CentralPanel::default().frame(edge);
        return grid.show(ui, |ui| grid::show(library, gallery, ui)).inner;
    };
    let black = edge.fill(egui::Color32::BLACK);
    let mut picked = Vec::new();
    if library.sorting.is_none() {
        let strip = Panel::bottom("strip").resizable(false).frame(black);
        let show = |ui: &mut egui::Ui| strip::show(library, gallery, view.at, ui);
        picked.extend(strip.show(ui, show).inner);
    }
    let photo = CentralPanel::default().frame(black);
    picked.extend(photo.show(ui, |ui| viewer::show(library, view, gallery, ui)).inner);
    picked
}
