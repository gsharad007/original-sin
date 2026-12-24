//! The dialog that lets the phones and computers at home look at the
//! library: a switch, the address and code to give them, and what they
//! sent. Everything has its place whether the door is open or shut.

use eframe::egui::{self, Color32, Id, Modal, Rect, RichText, Sense, vec2};
use sin_cast::NearestFrom;

use super::library::fixed::{line, slot};
use super::library::muted;
use super::widgets::{plain, primary};
use crate::app::home::{Door, Doorway, Home, Msg as AtHome, told};
use crate::app::{App, Msg};
use crate::theme;

const WIDTH: f32 = 480.0;
/// The side of the square to scan.
const SQUARE: f32 = 180.0;
/// How many light squares there are around it, for a camera to find it.
const MARGIN: usize = 3;

const MEANING: &str = "They can look through every photo and search, keep copies, and send photos, \
                        which wait here until you import them. They can change and delete nothing. \
                        It works on your home network only, while this app is open, and is not \
                        encrypted: turn it on only on a network you trust.";
const PLACES: &str = "Some phones leave out where a photo was taken when a browser sends it. Copied \
                        with a cable, photos keep it.";

pub(super) fn show(app: &App, ui: &egui::Ui) -> Vec<Msg> {
    if !app.home.asking {
        return Vec::new();
    }
    let shown = Modal::new(Id::unique("home")).show(ui.ctx(), |ui| dialog(&app.home, ui));
    let closed = shown.should_close().then_some(AtHome::Close);
    shown.inner.into_iter().chain(closed).map(Msg::from).collect()
}

fn dialog(home: &Home, ui: &mut egui::Ui) -> Vec<AtHome> {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.label(RichText::new("Photos on the phones at home").strong().size(16.0));
    let switched = switch(home, ui);
    let renewed = slot(ui, ("door", SQUARE + 4.0), |ui| door(home, ui));
    meaning(home, ui);
    [switched, renewed, buttons(home, ui)].into_iter().flatten().collect()
}

fn meaning(home: &Home, ui: &mut egui::Ui) {
    ui.label(muted(MEANING).small());
    line(ui, WIDTH, told(home.waiting));
    ui.label(muted(PLACES).small());
}

fn switch(home: &Home, ui: &mut egui::Ui) -> Option<AtHome> {
    let mut on = home.on;
    let ticked = ui.checkbox(&mut on, "Let phones and computers at home look at this library");
    ticked.changed().then_some(AtHome::Switch(on))
}

/// The square, and beside it what it says in letters.
fn door(home: &Home, ui: &mut egui::Ui) -> Option<AtHome> {
    let shut = Doorway::default();
    let doorway = if let Door::Open(doorway) = &home.door { doorway } else { &shut };
    ui.horizontal(|ui| {
        square(&doorway.square, ui);
        ui.add_space(8.0);
        ui.vertical(|ui| written(home, doorway, ui)).inner
    })
    .inner
}

fn written(home: &Home, doorway: &Doorway, ui: &mut egui::Ui) -> Option<AtHome> {
    let width = ui.available_width();
    ui.label(muted("Scan the square with the phone's camera, or type this into its browser:"));
    line(ui, width, large(doorway.address.as_deref().unwrap_or("\u{2013}")));
    ui.label(muted("Then the code:"));
    line(ui, width, large(if doorway.code.is_empty() { "\u{2013}" } else { &doorway.spelled }));
    line(ui, width, RichText::new(trouble(home)).color(theme::DANGER));
    ways(doorway, ui)
}

fn large(words: &str) -> RichText {
    RichText::new(words).monospace().size(15.0)
}

/// Why no one can come in although they may.
fn trouble(home: &Home) -> &str {
    match &home.door {
        Door::Stuck(why) => why,
        Door::Open(doorway) if doorway.address.is_none() => "This computer is on no home network.",
        Door::Open(_) | Door::Shut => "",
    }
}

fn ways(doorway: &Doorway, ui: &mut egui::Ui) -> Option<AtHome> {
    let row = |ui: &mut egui::Ui| {
        if small(ui, "Copy link", doorway.link.is_some()).clicked() {
            ui.ctx().copy_text(doorway.link.clone().unwrap_or_default());
        }
        let new = small(ui, "New code", !doorway.code.is_empty());
        new.on_hover_text("Shuts out everyone who was let in before.").clicked()
    };
    ui.horizontal(row).inner.then_some(AtHome::NewCode)
}

fn small(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(label))
}

/// Draws the square in black on white, or an empty place for it.
fn square(rows: &[Vec<bool>], ui: &mut egui::Ui) {
    let rect = ground(rows.is_empty(), ui);
    let step = SQUARE / f32::nearest_from(rows.len() + 2 * MARGIN);
    for (x, y) in dark(rows) {
        let at = rect.min + vec2(f32::nearest_from(x), f32::nearest_from(y)) * step;
        ui.painter().rect_filled(Rect::from_min_size(at, vec2(step, step)), 0.0, Color32::BLACK);
    }
}

fn ground(empty: bool, ui: &mut egui::Ui) -> Rect {
    let (rect, response) = ui.allocate_exact_size(vec2(SQUARE, SQUARE), Sense::hover());
    let label = "A square to scan with a phone's camera";
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label));
    ui.painter().rect_filled(rect, 4.0, if empty { theme::CARD } else { Color32::WHITE });
    rect
}

/// Where the dark squares are, counted from the corner of the margin.
fn dark(rows: &[Vec<bool>]) -> impl Iterator<Item = (usize, usize)> {
    rows.iter().zip(MARGIN..).flat_map(|(row, y)| {
        row.iter().zip(MARGIN..).filter(|(dark, _)| **dark).map(move |(_, x)| (x, y))
    })
}

fn buttons(home: &Home, ui: &mut egui::Ui) -> Option<AtHome> {
    ui.horizontal(|ui| {
        let import = primary(ui, "Import what was sent\u{2026}", home.waiting > 0).clicked();
        let close = plain(ui, "Close", true).clicked();
        import.then_some(AtHome::Import).or_else(|| close.then_some(AtHome::Close))
    })
    .inner
}
