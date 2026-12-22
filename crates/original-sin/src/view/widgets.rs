use eframe::egui::{self, Atom, Button, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use crate::theme;

/// Wide enough for any count, so that the buttons beside it stay put.
const PRIMARY: egui::Vec2 = egui::vec2(180.0, 28.0);

pub(super) fn card<R>(
    ui: &mut egui::Ui,
    outline: Option<Color32>,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let stroke = outline.map_or(Stroke::NONE, |color| Stroke::new(2.0, color));
    Frame::new()
        .fill(theme::CARD)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, body)
}

/// The words in the middle of a button wider than they are.
fn centred(text: RichText) -> (Atom<'static>, RichText, Atom<'static>) {
    (Atom::grow(), text, Atom::grow())
}

/// The one button a page is for, which Enter clicks too.
pub(super) fn primary(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let button = stressed(ui, label, enabled);
    super::reach::primary(ui, &button);
    button
}

pub(super) fn stressed(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let text = RichText::new(label).strong().color(Color32::WHITE);
    let button = Button::new(centred(text)).fill(theme::ACCENT).min_size(PRIMARY);
    ui.add_enabled(enabled, button)
}

/// A plain button as large as the stressed one it may stand in for.
pub(super) fn plain(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, Button::new(centred(RichText::new(label))).min_size(PRIMARY))
}

pub(super) fn positive(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let text = RichText::new(label).strong().color(Color32::BLACK);
    let button = Button::new(centred(text))
        .fill(theme::bucket_color(crate::model::Bucket::ToImport))
        .min_size(PRIMARY);
    ui.add(button)
}

pub(super) fn badge(ui: &mut egui::Ui, label: &str, color: Color32) {
    let text = RichText::new(label).color(Color32::BLACK).small().strong();
    Frame::new()
        .fill(color)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(text);
        });
}

pub(super) fn path_label(ui: &mut egui::Ui, path: &std::path::Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add(
            egui::Label::new(RichText::new(name).strong()).wrap_mode(egui::TextWrapMode::Extend),
        );
        ui.add(egui::Label::new(muted(folder).small()).truncate());
    });
}

pub(super) fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(theme::MUTED)
}

/// A cross at a point, its arms so long.
pub(crate) fn cross(painter: &egui::Painter, (at, arm): (egui::Pos2, f32), line: egui::Stroke) {
    for way in [egui::Vec2::X, egui::Vec2::Y] {
        painter.line_segment([at - way * arm, at + way * arm], line);
    }
}
