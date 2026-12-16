//! Camera settings and a histogram, like `FastStone`'s and Lightroom's info
//! panels. Read from the file only while the section is open.

use eframe::egui::{self, Color32, Grid, Pos2, Rect, Sense, Shape, Stroke, vec2};
use sin_catalog::Entry;
use sin_library::picture::Histogram;

use super::muted;
use crate::app::Msg;
use crate::app::library::{Library, tools};

const HEIGHT: f32 = 70.0;

pub(super) fn show(library: &Library, at: usize, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    let header = egui::CollapsingHeader::new("Camera details").id_salt("camera-details");
    header.show(ui, |ui| body(library, at, entry, ui)).body_returned.unwrap_or_default()
}

fn body(library: &Library, at: usize, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
    if entry.is_video() {
        ui.label(muted("Videos have no camera details here."));
        return Vec::new();
    }
    let Some(details) = library.current_details() else {
        ui.label(muted("Reading\u{2026}"));
        return vec![tools::Msg::WantDetails(at).into()];
    };
    if let Some(histogram) = &details.histogram {
        paint(histogram, ui);
    }
    fields(&details.fields, ui);
    Vec::new()
}

fn fields(fields: &[(String, String)], ui: &mut egui::Ui) {
    if fields.is_empty() {
        ui.label(muted("This file keeps no camera details."));
    }
    Grid::new("camera-fields").num_columns(2).striped(true).show(ui, |ui| {
        for (label, value) in fields {
            ui.label(muted(label.as_str()));
            ui.label(value.as_str());
            ui.end_row();
        }
    });
}

/// Brightness as grey bars with the three channels drawn over it.
fn paint(histogram: &Histogram, ui: &mut egui::Ui) {
    let width = ui.available_width().max(64.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_gray(18));
    let tallest = tallest(histogram);
    let point = |level: usize, count: u32| {
        let x = rect.width().mul_add(fraction(level, 256), rect.left());
        Pos2::new(x, (-rect.height()).mul_add(height(count, tallest), rect.bottom()))
    };
    for (level, &count) in histogram.luma.iter().enumerate() {
        let bar = Rect::from_min_max(point(level, count), point(level + 1, 0));
        painter.rect_filled(bar, 0.0, Color32::from_gray(90));
    }
    lines(&painter, histogram, point);
}

fn lines(painter: &egui::Painter, histogram: &Histogram, point: impl Fn(usize, u32) -> Pos2) {
    let channels = [
        (&histogram.red, Color32::from_rgb(239, 68, 68)),
        (&histogram.green, Color32::from_rgb(34, 197, 94)),
        (&histogram.blue, Color32::from_rgb(59, 130, 246)),
    ];
    for (counts, colour) in channels {
        let line: Vec<Pos2> = counts.iter().enumerate().map(|(l, &c)| point(l, c)).collect();
        painter.add(Shape::line(line, Stroke::new(1.0, colour.gamma_multiply(0.8))));
    }
}

/// The scale's top: the highest count away from the two clipped ends,
/// so a burnt-out sky does not flatten everything else.
fn tallest(histogram: &Histogram) -> u32 {
    let inner = |counts: &[u32; 256]| counts[1..255].iter().copied().max().unwrap_or(0);
    [&histogram.red, &histogram.green, &histogram.blue, &histogram.luma]
        .into_iter()
        .map(inner)
        .max()
        .unwrap_or(0)
        .max(1)
}

#[expect(clippy::cast_precision_loss, reason = "small counts drawn as fractions")]
fn fraction(part: usize, whole: usize) -> f32 {
    part as f32 / whole.max(1) as f32
}

#[expect(clippy::cast_precision_loss, reason = "counts drawn as fractions of the tallest")]
fn height(count: u32, tallest: u32) -> f32 {
    (count as f32 / tallest as f32).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_ignores_clipped_ends() {
        let mut histogram =
            Histogram { red: [0; 256], green: [0; 256], blue: [0; 256], luma: [0; 256] };
        histogram.luma[255] = 1_000;
        histogram.red[10] = 40;
        assert_eq!(tallest(&histogram), 40);
        assert!((height(1_000, 40) - 1.0).abs() < f32::EPSILON);
        assert!((fraction(256, 256) - 1.0).abs() < f32::EPSILON);
    }
}
