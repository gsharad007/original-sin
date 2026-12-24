//! Camera settings and a histogram, like `FastStone`'s and Lightroom's info
//! panels. Read from the file only while their tab is open.

use eframe::egui::{self, Color32, Grid, Pos2, Rect, Sense, Shape, Stroke, vec2};
use sin_catalog::Entry;
use sin_imaging::picture::Histogram;

use super::muted;
use crate::app::Msg;
use crate::app::library::{Library, tools};
use sin_cast::NearestFrom;

const HEIGHT: f32 = 70.0;

pub(super) fn show(library: &Library, at: usize, entry: &Entry, ui: &mut egui::Ui) -> Vec<Msg> {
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
    let known = library.is_away(entry.path()).then(|| known(entry));
    fields(known.as_ref().unwrap_or(&details.fields), ui);
    Vec::new()
}

/// What the library knows of how the photo was taken without reading it.
fn known(entry: &Entry) -> Vec<(String, String)> {
    let known = KNOWN.iter().filter_map(|(label, of)| Some(((*label).to_owned(), of(entry)?)));
    known.collect()
}

/// What a photo's own detail is, if the library knows it.
type Known = (&'static str, fn(&Entry) -> Option<String>);

const KNOWN: [Known; 7] = [
    ("Pixels", |entry| entry.facts.shape.map(|s| format!("{} \u{d7} {}", s.width(), s.height()))),
    ("Camera", |entry| entry.camera_name().map(str::to_owned)),
    ("Lens", |entry| entry.lens().map(str::to_owned)),
    ("Exposure", |entry| entry.facts.shot.as_deref()?.exposure.map(seconds)),
    ("Aperture", |entry| entry.facts.shot.as_deref()?.aperture.map(|f| format!("f/{f}"))),
    ("ISO", |entry| entry.facts.shot.as_deref()?.iso.map(|iso| iso.to_string())),
    ("Focal length", |entry| entry.facts.shot.as_deref()?.focal.map(|mm| format!("{mm} mm"))),
];

/// An exposure as cameras show it: 1/250 s, or 2.5 s.
fn seconds(time: f64) -> String {
    if time < 0.4 { format!("1/{:.0} s", 1.0 / time) } else { format!("{time:.1} s") }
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

fn fraction(part: usize, whole: usize) -> f32 {
    f32::nearest_from(part) / f32::nearest_from(whole.max(1))
}

fn height(count: u32, tallest: u32) -> f32 {
    (f32::nearest_from(count) / f32::nearest_from(tallest)).min(1.0)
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
