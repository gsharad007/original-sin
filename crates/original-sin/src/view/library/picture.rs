//! Drawing a picture fitted into a space and turned as the user asked.

use eframe::egui::{self, Color32, Rect, TextureHandle, Vec2};
use sin_catalog::Rotation;

/// The picture's size on screen before scaling, after turning.
pub(crate) fn turned(texture: &TextureHandle, rotation: Rotation) -> Vec2 {
    let size = texture.resolution_vec2();
    if rotation.turns() % 2 == 1 { Vec2::new(size.y, size.x) } else { size }
}

/// The scale that fits `image` inside `area`, never enlarging past `limit`.
pub(crate) fn fit_scale(image: Vec2, area: Vec2, limit: f32) -> f32 {
    if image.x <= 0.0 || image.y <= 0.0 {
        return 1.0;
    }
    (area.x / image.x).min(area.y / image.y).min(limit)
}

/// Paints `texture` at `scale`, centred on `centre`, turned by `rotation`.
pub(crate) fn paint(
    ui: &egui::Ui,
    texture: &TextureHandle,
    centre: egui::Pos2,
    scale: f32,
    rotation: Rotation,
) {
    let rect = Rect::from_center_size(centre, texture.resolution_vec2() * scale);
    let angle = f32::from(rotation.degrees()).to_radians();
    egui::Image::new(texture).rotate(angle, Vec2::splat(0.5)).paint_at(ui, rect);
}

/// Paints `texture` as large as fits in `area`, up to its own size, and
/// says where it went.
pub(crate) fn fitted(
    ui: &egui::Ui,
    texture: &TextureHandle,
    area: Rect,
    rotation: Rotation,
) -> Rect {
    let size = turned(texture, rotation);
    let scale = fit_scale(size, area.size(), 1.0);
    paint(ui, texture, area.center(), scale, rotation);
    Rect::from_center_size(area.center(), size * scale)
}

/// Paints `texture` over the whole of `area`, cutting off what does not
/// fit, and says where all of it would go.
pub(crate) fn filling(
    ui: &egui::Ui,
    texture: &TextureHandle,
    area: Rect,
    rotation: Rotation,
) -> Rect {
    let size = turned(texture, rotation);
    let scale = (area.width() / size.x.max(1.0)).max(area.height() / size.y.max(1.0));
    let rect = Rect::from_center_size(area.center(), texture.resolution_vec2() * scale);
    ui.painter_at(area).add(turned_mesh(texture, rect, rotation));
    Rect::from_center_size(area.center(), size * scale)
}

/// All of `texture` over `rect`, turned about its middle.
fn turned_mesh(texture: &TextureHandle, rect: Rect, rotation: Rotation) -> egui::Mesh {
    let whole = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    let mut mesh = egui::Mesh::with_texture(texture.id());
    mesh.add_rect_with_uv(rect, whole, Color32::WHITE);
    let angle = f32::from(rotation.degrees()).to_radians();
    mesh.rotate(egui::emath::Rot2::from_angle(angle), rect.center());
    mesh
}

/// A dim box where a picture will appear once loaded.
pub(crate) fn placeholder(ui: &egui::Ui, area: Rect, label: &str) {
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 4.0, Color32::from_gray(38));
    let font = egui::FontId::proportional((area.height() / 4.0).clamp(10.0, 28.0));
    painter.text(area.center(), egui::Align2::CENTER_CENTER, label, font, Color32::from_gray(110));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_keeps_the_aspect_and_the_limit() {
        let scale = fit_scale(Vec2::new(400.0, 200.0), Vec2::new(100.0, 100.0), 1.0);
        assert!((scale - 0.25).abs() < 1e-6);
        assert!(
            (fit_scale(Vec2::new(10.0, 10.0), Vec2::new(100.0, 100.0), 1.0) - 1.0).abs() < 1e-6
        );
        assert!((fit_scale(Vec2::ZERO, Vec2::new(1.0, 1.0), 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_quarter_turn_swaps_the_sides() {
        let ctx = egui::Context::default();
        let image = egui::ColorImage::filled([4, 2], Color32::RED);
        let texture = ctx.load_texture("t", image, egui::TextureOptions::LINEAR);
        assert_eq!(turned(&texture, Rotation::quarter_turns(1)), Vec2::new(2.0, 4.0));
        assert_eq!(turned(&texture, Rotation::quarter_turns(2)), Vec2::new(4.0, 2.0));
    }
}
