//! The Library tab: collections, grid and info panel, or the viewer.

mod collage;
mod crop;
mod details;
mod faces;
mod family;
mod grid;
mod growing;
mod info;
mod keys;
mod menu;
mod movie;
mod organise;
mod picture;
mod print;
mod retouch;
mod sidebar;
mod sorting;
mod toolbar;
mod video;
mod viewer;

use eframe::egui::{
    self, CentralPanel, Frame, Id, Margin, Modal, Panel, ProgressBar, RichText, TextEdit,
};

use crate::app::Msg;
use crate::app::library::{Field, Library, Status, edit, load};
use crate::app::tasks::Kind;
use crate::gallery::Gallery;
use crate::model::{self as merge, Side};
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

/// A dialog over the window: what it picks, then `enter` if Enter is
/// pressed and there is one, then `close` if it was closed.
pub(super) fn dialog_over(
    (ui, id): (&egui::Ui, &str),
    (enter, close): (Option<Msg>, Msg),
    dialog: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    let shown = Modal::new(Id::unique(id)).show(ui.ctx(), dialog);
    let closed = shown.should_close();
    let mut picked = shown.inner;
    picked.extend(enter.filter(|_| consume_enter(ui)));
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

/// A one-line text field bound to a draft; Enter commits it.
pub(crate) fn field(library: &Library, ui: &mut egui::Ui, field: Field, hint: &str) -> Vec<Msg> {
    let mut text = library.draft(field).to_owned();
    let typed =
        ui.add(TextEdit::singleline(&mut text).hint_text(hint).desired_width(f32::INFINITY));
    let entered = typed.lost_focus() && consume_enter(ui);
    let mut picked: Vec<Msg> =
        typed.changed().then(|| edit::Msg::Draft(field, text).into()).into_iter().collect();
    picked.extend(entered.then(|| edit::Msg::Commit(field).into()));
    picked
}

pub(crate) fn show(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    match &library.status {
        Status::Closed => closed(ui),
        Status::Opening => {
            let open = library.tasks.get(Kind::Open);
            opening(open.map_or(0, |t| t.done), open.map_or(0, |t| t.total), ui)
        }
        Status::Failed(why) => failed(why, ui),
        Status::Open => {
            let mut picked = match &library.viewer {
                Some(view) => in_viewer(library, view, gallery, ui),
                None => browser(library, gallery, ui),
            };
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
    picked
}

fn closed(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.heading("Your photo library");
        ui.label(muted(
            "Choose the folder that holds your photos. Nothing in it moves unless you ask;",
        ));
        ui.label(muted("tags, ratings and captions go into small .xmp files beside each photo."));
        ui.add_space(12.0);
        ui.button("Choose library folder\u{2026}")
            .clicked()
            .then(|| merge::Msg::Browse(Side::Library).into())
    })
    .inner
    .into_iter()
    .collect()
}

fn opening(done: usize, total: usize, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.heading("Opening your library");
        let fraction =
            if total == 0 { 0.0 } else { f32::nearest_from(done) / f32::nearest_from(total) };
        ui.add(
            ProgressBar::new(fraction).show_percentage().animate(total == 0).desired_width(360.0),
        );
        ui.label(muted(format!("{} of {} files", text::count(done), text::count(total))));
    });
    Vec::new()
}

fn failed(why: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.label(RichText::new(format!("Could not open the library: {why}")).color(theme::DANGER));
        let again = ui.button("Try again").clicked().then(|| load::Msg::Reload.into());
        let other = ui
            .button("Choose another folder\u{2026}")
            .clicked()
            .then(|| merge::Msg::Browse(Side::Library).into());
        again.into_iter().chain(other).collect()
    })
    .inner
}

/// A resizable side panel in the panel colour, this wide to begin with,
/// and what is picked in it.
fn side(
    (panel, width): (Panel, f32),
    ui: &mut egui::Ui,
    show: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    let frame = Frame::new().fill(theme::PANEL).inner_margin(Margin::same(10));
    panel.resizable(true).default_size(width).frame(frame).show(ui, show).inner
}

fn browser(library: &Library, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = side((Panel::left("collections"), 230.0), ui, |ui| sidebar::show(library, ui));
    picked.extend(side((Panel::right("info"), 280.0), ui, |ui| info::show(library, ui)));
    Panel::top("toolbar").frame(Frame::new().inner_margin(Margin::symmetric(10, 8))).show(
        ui,
        |ui| {
            picked.extend(toolbar::show(library, ui));
        },
    );
    CentralPanel::default().frame(Frame::new().inner_margin(Margin::same(8))).show(ui, |ui| {
        picked.extend(faces::banner(library, ui));
        picked.extend(grid::show(library, gallery, ui));
    });
    picked
}

fn in_viewer(
    library: &Library,
    view: &crate::app::library::Viewer,
    gallery: &Gallery,
    ui: &mut egui::Ui,
) -> Vec<Msg> {
    let mut picked = side((Panel::right("viewer-info"), 280.0), ui, |ui| {
        let mut picked: Vec<Msg> = retouch::tabs(library, ui).into_iter().collect();
        if library.retouch.open {
            picked.extend(retouch::show(library, ui));
        } else {
            picked.extend(info::show(library, ui));
        }
        picked
    });
    CentralPanel::default()
        .frame(Frame::new().fill(egui::Color32::BLACK).inner_margin(Margin::same(6)))
        .show(ui, |ui| {
            picked.extend(viewer::show(library, view, gallery, ui));
        });
    picked
}
