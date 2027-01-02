//! Drawing a picture fitted into a space and turned as the user asked.

use eframe::egui::{self, Color32, Rect, TextureHandle, Vec2};
use sin_catalog::Rotation;

/// The size of a picture after turning.
pub(crate) fn turned(size: Vec2, rotation: Rotation) -> Vec2 {
    if rotation.turns() % 2 == 1 { size.yx() } else { size }
}

/// The scale that fits `image` inside `area`, never enlarging past `limit`.
pub(crate) fn fit_scale(image: Vec2, area: Vec2, limit: f32) -> f32 {
    if image.x <= 0.0 || image.y <= 0.0 {
        return 1.0;
    }
    (area.x / image.x).min(area.y / image.y).min(limit)
}

/// All of a picture, as the share of it to paint.
pub(crate) const ALL: Rect = Rect { min: egui::Pos2::ZERO, max: egui::pos2(1.0, 1.0) };

/// The `seen` share of a picture, turned as the user asked.
pub(crate) struct Turned<'a> {
    pub texture: &'a TextureHandle,
    pub seen: Rect,
    pub rotation: Rotation,
}

impl Turned<'_> {
    /// Paints it over `rect`, which it fills after its turns.
    pub(crate) fn paint(&self, rect: Rect, painter: &egui::Painter) {
        let unturned = Rect::from_center_size(rect.center(), turned(rect.size(), self.rotation));
        let mut mesh = egui::Mesh::with_texture(self.texture.id());
        mesh.add_rect_with_uv(unturned, self.seen, Color32::WHITE);
        mesh.rotate(turning(self.rotation), rect.center());
        painter.add(mesh);
    }
}

/// Paints `texture` as large as fits in `area`, up to its own size, and
/// says where it went.
pub(crate) fn fitted(
    ui: &egui::Ui,
    texture: &TextureHandle,
    area: Rect,
    rotation: Rotation,
) -> Rect {
    let size = turned(texture.resolution_vec2(), rotation);
    let scale = fit_scale(size, area.size(), 1.0);
    let rect = Rect::from_center_size(area.center(), size * scale);
    Turned { texture, seen: ALL, rotation }.paint(rect, &ui.painter_at(area));
    rect
}

/// Paints `texture` over the whole of `area`, cutting off what does not
/// fit, and says where all of it would go.
pub(crate) fn filling(
    ui: &egui::Ui,
    texture: &TextureHandle,
    area: Rect,
    rotation: Rotation,
) -> Rect {
    let size = turned(texture.resolution_vec2(), rotation);
    let scale = (area.width() / size.x.max(1.0)).max(area.height() / size.y.max(1.0));
    let rect = Rect::from_center_size(area.center(), size * scale);
    Turned { texture, seen: ALL, rotation }.paint(rect, &ui.painter_at(area));
    rect
}

/// The turn of the picture as the user asked.
pub(crate) fn turning(rotation: Rotation) -> egui::emath::Rot2 {
    egui::emath::Rot2::from_angle(f32::from(rotation.degrees()).to_radians())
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
    use crate::view::library::viewer::testing::{drawn, on_a_screen, texture};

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
    fn a_picture_is_painted_over_all_of_the_square_or_as_large_as_fits() {
        let laid = on_a_screen(1.0, |ui| {
            let texture = texture(ui.ctx(), (400, 200));
            let area = Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(100.0, 50.0));
            let tall = Rect::from_min_size(area.min, Vec2::new(50.0, 100.0));
            let painted = |place: fn(&egui::Ui, &TextureHandle, Rect, Rotation) -> Rect, area| {
                let before = drawn(ui);
                let rect = place(ui, &texture, area, Rotation::default());
                (rect.size(), rect.center() == area.center(), drawn(ui) - before)
            };
            [painted(filling, area), painted(filling, tall), painted(fitted, tall)]
        });
        let sizes = [(100.0, 50.0), (200.0, 100.0), (50.0, 25.0)];
        assert_eq!(laid, sizes.map(|(width, height)| (Vec2::new(width, height), true, 1)));
    }

    #[test]
    fn a_quarter_turn_swaps_the_sides() {
        let size = Vec2::new(4.0, 2.0);
        assert_eq!(turned(size, Rotation::quarter_turns(1)), Vec2::new(2.0, 4.0));
        assert_eq!(turned(size, Rotation::quarter_turns(2)), size);
    }
}
