use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

use crate::model::Bucket;

pub(crate) const ACCENT: Color32 = Color32::from_rgb(139, 92, 246);
pub(crate) const PANEL: Color32 = Color32::from_rgb(23, 26, 33);
pub(crate) const CARD: Color32 = Color32::from_rgb(30, 34, 44);
pub(crate) const MUTED: Color32 = Color32::from_rgb(150, 158, 176);
pub(crate) const DANGER: Color32 = Color32::from_rgb(248, 113, 113);
const BACKGROUND: Color32 = Color32::from_rgb(15, 17, 21);

pub(crate) const fn bucket_color(bucket: Bucket) -> Color32 {
    match bucket {
        Bucket::ToImport => Color32::from_rgb(52, 211, 153),
        Bucket::NeedsReview => Color32::from_rgb(251, 191, 36),
        Bucket::AlreadyHave => Color32::from_rgb(96, 165, 250),
        Bucket::Duplicate => Color32::from_rgb(148, 163, 184),
    }
}

pub(crate) fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = PANEL;
    visuals.selection.bg_fill = ACCENT;
    visuals.hyperlink_color = ACCENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CARD);
    let round = CornerRadius::same(8);
    for widget in
        [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active]
    {
        widget.corner_radius = round;
    }
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|style| style.spacing.item_spacing = egui::vec2(10.0, 10.0));
}
