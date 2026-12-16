//! The print dialog: paper, layout, cropping and a sketch of the first page.

use eframe::egui::{self, Color32, ComboBox, Id, Modal, Rect, RichText, Sense, Stroke, vec2};
use sin_library::print::{Layout, Paper, PrintOptions, cells};

use super::{consume_enter, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::print::Msg as Print;
use crate::theme;

/// The sketch of a page is this tall, in points.
const SKETCH: f32 = 150.0;

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    if !library.printing.open {
        return Vec::new();
    }
    let count = library.print_photos().len();
    let options = library.printing.options;
    let shown = Modal::new(Id::unique("print")).show(ui.ctx(), |ui| dialog(count, options, ui));
    let close = shown.should_close();
    let mut picked = shown.inner;
    if consume_enter(ui) {
        picked.push(Print::Print.into());
    }
    if close {
        picked.push(Print::Close.into());
    }
    picked
}

fn dialog(count: usize, options: PrintOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(440.0);
    let photos = if count == 1 { "photo" } else { "photos" };
    ui.label(RichText::new(format!("Print {count} {photos}")).strong().size(16.0));
    ui.add_space(6.0);
    let mut picked = settings(options, ui);
    sketch(options, ui);
    ui.label(muted(summary(count, options)));
    ui.add_space(10.0);
    picked.extend(buttons(ui));
    picked
}

fn settings(options: PrintOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.horizontal(|ui| {
        ui.label("Paper");
        for paper in Paper::ALL {
            let chosen = ui.selectable_label(options.paper == paper, paper.name).clicked();
            picked.extend(chosen.then(|| Print::Paper(paper).into()));
        }
    });
    ComboBox::from_label("Layout").selected_text(options.layout.name()).show_ui(ui, |ui| {
        for (name, layout) in Layout::ALL {
            let chosen = ui.selectable_label(options.layout == layout, name).clicked();
            picked.extend(chosen.then(|| Print::Layout(layout).into()));
        }
    });
    let mut fill = options.fill;
    if ui.checkbox(&mut fill, "Crop photos to fill their spaces").changed() {
        picked.push(Print::Fill(fill).into());
    }
    picked
}

/// The first page, with a box where each photo goes.
fn sketch(options: PrintOptions, ui: &mut egui::Ui) {
    let paper = options.paper;
    let scale = SKETCH / tenths(paper.height);
    let size = vec2(tenths(paper.width) * scale, SKETCH);
    let (page, painter) = ui.allocate_painter(size, Sense::hover());
    let page = page.rect;
    painter.rect_filled(page, 2.0, Color32::WHITE);
    for cell in cells(paper, options.layout) {
        let at = page.min + vec2(tenths(cell.x), tenths(cell.y)) * scale;
        let space = Rect::from_min_size(at, vec2(tenths(cell.width), tenths(cell.height)) * scale);
        painter.rect(space, 0.0, theme::MUTED, Stroke::NONE, egui::StrokeKind::Inside);
    }
}

#[expect(clippy::cast_precision_loss, reason = "page sizes are far below 2^24 tenths")]
const fn tenths(value: u32) -> f32 {
    value as f32
}

fn summary(count: usize, options: PrintOptions) -> String {
    let pages = options.pages(count);
    let plural = if pages == 1 { "page" } else { "pages" };
    format!(
        "{pages} {plural} of {}. They open in your PDF viewer, which prints them.",
        options.paper.name
    )
}

fn buttons(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let print = ui.button("Print").clicked().then(|| Print::Print.into());
        let save = ui.button("Save as PDF\u{2026}").clicked().then(|| Print::Save.into());
        let close = ui.button("Cancel").clicked().then(|| Print::Close.into());
        [print, save, close].into_iter().flatten().collect()
    })
    .inner
}
