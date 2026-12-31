//! What the viewer's tests draw, and where.

use eframe::egui::{self, TextureHandle};
use sin_catalog::Entry;
use sin_core::Dimensions;

use crate::app::library::testing;

/// A photo whose file says it is this big.
pub(in crate::view::library) fn sized(width: u32, height: u32) -> Entry {
    let mut entry = testing::entry("a.jpg", "2024:03:01 10:00:00");
    entry.facts.shape = Dimensions::try_new(width, height);
    entry
}

pub(in crate::view::library) fn texture(ctx: &egui::Context, size: (u32, u32)) -> TextureHandle {
    let size = <[u32; 2]>::from(size).map(|side| usize::try_from(side).expect("a side"));
    let image = egui::ColorImage::filled(size, egui::Color32::GRAY);
    ctx.load_texture("t", image, egui::TextureOptions::LINEAR)
}

pub(super) fn run(ctx: &egui::Context, time: f64, mut show: impl FnMut(&egui::Ui)) {
    let input = egui::RawInput { time: Some(time), ..egui::RawInput::default() };
    ctx.run_ui(input, |ui| show(ui)).textures_delta.clear();
}

/// What `test` makes of a frame on a screen of this many pixels a point.
pub(in crate::view::library) fn on_a_screen<T>(dots: f32, test: impl Fn(&egui::Ui) -> T) -> T {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(dots);
    let mut made = None;
    for time in [0.0, 1.0] {
        run(&ctx, time, |ui| made = Some(test(ui)));
    }
    made.expect("a frame")
}

/// How many shapes were drawn in this frame so far.
pub(in crate::view::library) fn drawn(ui: &egui::Ui) -> usize {
    let count = |shapes: &egui::layers::PaintList| shapes.all_entries().count();
    ui.ctx().graphics(|all| all.get(ui.layer_id()).map_or(0, count))
}
