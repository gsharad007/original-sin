//! The collage dialog: style, shape, background and spacing, with a sketch
//! of where each photo goes.

use eframe::egui::{self, Color32, Id, Modal, Rect, RichText, Sense, Stroke, StrokeKind, vec2};
use sin_library::collage::{CollageOptions, FOLDER, Shape, Spot, Style, grid, mosaic, spots};

use super::{consume_enter, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::collage::Msg as Collage;
use crate::theme;

/// The sketch is this tall, in points.
const SKETCH: f32 = 140.0;

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    if !library.collaging.open {
        return Vec::new();
    }
    let shapes = shapes(library);
    let options = library.collaging.options;
    let shown = Modal::new(Id::unique("collage")).show(ui.ctx(), |ui| dialog(&shapes, options, ui));
    let close = shown.should_close();
    let mut picked = shown.inner;
    if consume_enter(ui) {
        picked.push(Collage::Make.into());
    }
    if close {
        picked.push(Collage::Close.into());
    }
    picked
}

/// Each photo's shape, width over height, as it is shown.
fn shapes(library: &Library) -> Vec<f64> {
    let photos = library.collage_photos().into_iter().filter_map(|at| library.catalog.get(at));
    photos
        .map(|entry| {
            let (w, h) = entry.facts.shape.map_or((3, 2), |shape| (shape.width(), shape.height()));
            let (w, h) = if entry.meta.rotation.turns() % 2 == 1 { (h, w) } else { (w, h) };
            f64::from(w.max(1)) / f64::from(h.max(1))
        })
        .collect()
}

fn dialog(shapes: &[f64], options: CollageOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(440.0);
    ui.label(RichText::new(format!("Collage of {} photos", shapes.len())).strong().size(16.0));
    ui.add_space(6.0);
    let mut picked = settings(options, ui);
    sketch(shapes, options, ui);
    ui.label(muted(format!(
        "Saved as a new photo in the library's {FOLDER} folder; the photos stay as they are."
    )));
    ui.add_space(10.0);
    picked.extend(buttons(ui));
    picked
}

/// A row of choices; whichever is clicked.
fn row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    (choices, now): (&[(&str, T)], T),
) -> Option<T> {
    ui.horizontal(|ui| {
        ui.label(label);
        let clicked = choices.iter().map(|&(name, value)| {
            ui.selectable_label(value == now, name).clicked().then_some(value)
        });
        clicked.collect::<Vec<_>>().into_iter().flatten().next()
    })
    .inner
}

fn settings(options: CollageOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    let shapes: Vec<(&str, Shape)> = Shape::ALL.iter().map(|shape| (shape.name, *shape)).collect();
    let colours = [("White", true), ("Black", false)];
    let mut picked: Vec<Msg> = [
        row(ui, "Style", (&Style::ALL, options.style)).map(|style| Collage::Style(style).into()),
        row(ui, "Shape", (&shapes, options.shape)).map(|shape| Collage::Shape(shape).into()),
        row(ui, "Background", (&colours, options.white)).map(|white| Collage::White(white).into()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut spaced = options.spaced;
    let pile = options.style == Style::Pile;
    let spacing = ui.add_enabled(!pile, egui::Checkbox::new(&mut spaced, "Space between photos"));
    picked.extend(spacing.changed().then(|| Collage::Spaced(spaced).into()));
    picked
}

/// The collage in miniature, a box where each photo goes.
fn sketch(shapes: &[f64], options: CollageOptions, ui: &mut egui::Ui) {
    let size = options.shape.pixels();
    let scale = SKETCH / points(size.1);
    let (response, painter) =
        ui.allocate_painter(vec2(points(size.0) * scale, SKETCH), Sense::hover());
    let canvas = response.rect;
    let background = if options.white { Color32::WHITE } else { Color32::BLACK };
    painter.rect_filled(canvas, 2.0, background);
    for (x, y, width, height) in boxes(shapes, options) {
        let at = canvas.min + vec2(points(x), points(y)) * scale;
        let space = Rect::from_min_size(at, vec2(points(width), points(height)) * scale);
        let edge = Stroke::new(1.0, background);
        painter.rect(space.intersect(canvas), 0.0, theme::MUTED, edge, StrokeKind::Inside);
    }
}

/// Where each photo goes, in the collage's pixels.
fn boxes(shapes: &[f64], options: CollageOptions) -> Vec<(u32, u32, u32, u32)> {
    let size = options.shape.pixels();
    let gap = if options.spaced { sin_library::collage::LONG / 150 } else { 0 };
    let cells = match options.style {
        Style::Grid => grid(shapes.len(), size, gap),
        Style::Mosaic => mosaic(shapes, size, gap),
        Style::Pile => return spots(shapes.len(), size).iter().map(pile_box).collect(),
    };
    cells.iter().map(|cell| (cell.x, cell.y, cell.width, cell.height)).collect()
}

/// A tossed photo, drawn straight in the sketch.
const fn pile_box(spot: &Spot) -> (u32, u32, u32, u32) {
    let (width, height) = (spot.side, spot.side * 3 / 4);
    let left = pixel(spot.centre.0).saturating_sub(width / 2);
    let top = pixel(spot.centre.1).saturating_sub(height / 2);
    (left, top, width, height)
}

#[expect(clippy::cast_precision_loss, reason = "collage sizes are far below 2^24 pixels")]
const fn points(value: u32) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float cast saturates, and collages are far inside u32"
)]
const fn pixel(value: f64) -> u32 {
    value as u32
}

fn buttons(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let make = ui.button("Make collage").clicked().then(|| Collage::Make.into());
        let close = ui.button("Cancel").clicked().then(|| Collage::Close.into());
        [make, close].into_iter().flatten().collect()
    })
    .inner
}
