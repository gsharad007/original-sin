use eframe::egui::{self, Button, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use crate::theme;

pub(super) fn card<R>(
    ui: &mut egui::Ui,
    outline: Option<Color32>,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let stroke = outline.map_or(Stroke::NONE, |color| Stroke::new(2.0, color));
    Frame::new()
        .fill(theme::CARD)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, body)
}

pub(super) fn primary(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let text = RichText::new(label).strong().size(16.0).color(Color32::WHITE);
    let button = Button::new(text).fill(theme::ACCENT).min_size(egui::vec2(140.0, 36.0));
    ui.add_enabled(enabled, button)
}

pub(super) fn positive(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let text = RichText::new(label).strong().size(16.0).color(Color32::BLACK);
    let button = Button::new(text)
        .fill(theme::bucket_color(crate::model::Bucket::ToImport))
        .min_size(egui::vec2(140.0, 36.0));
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
