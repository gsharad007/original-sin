//! The full-size viewer: fit or zoom, drag to pan, wheel to zoom, arrows to
//! step, Space for a slideshow and C to compare up to four photos, zoomed
//! and panned together.

use eframe::egui::{self, Rect, Sense, Vec2};
use sin_catalog::Entry;

use super::{keys, muted, picture};
use crate::app::Msg;
use crate::app::library::{Library, Viewer, Zoom, viewer};
use crate::gallery::{Gallery, Key};

pub(super) fn show(
    library: &Library,
    view: &Viewer,
    gallery: &Gallery,
    ui: &mut egui::Ui,
) -> Vec<Msg> {
    let mut picked = bar(library, view, ui);
    let area = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(area, Sense::click_and_drag());
    preload(library, view, gallery);
    let panes = panes(area, 1 + view.compare.len());
    let fitted = draw(library, gallery, ui, (view.at, view), panes[0]);
    for (&other, &pane) in view.compare.iter().zip(&panes[1..]) {
        draw(library, gallery, ui, (other, view), pane);
    }
    picked.extend(gestures(&response, ui, fitted));
    picked.extend(keys::viewer(library, fitted, ui));
    if let Some(show) = view.slideshow {
        let now = ui.input(|input| input.time);
        picked.extend((now >= show.next_at).then(|| viewer::Msg::Advance(now).into()));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    picked
}

/// One pane per photo: whole, side by side, or two by two.
fn panes(area: Rect, count: usize) -> Vec<Rect> {
    match count {
        0 | 1 => vec![area],
        2 => {
            let (left, right) = area.split_left_right_at_fraction(0.5);
            vec![left.shrink(2.0), right.shrink(2.0)]
        }
        _ => {
            let (top, bottom) = area.split_top_bottom_at_fraction(0.5);
            let (a, b) = top.split_left_right_at_fraction(0.5);
            let (c, d) = bottom.split_left_right_at_fraction(0.5);
            [a, b, c, d].into_iter().take(count).map(|pane| pane.shrink(2.0)).collect()
        }
    }
}

/// Asks for the photos either side before the one on screen, so stepping
/// shows them at once. The loader works newest wish first, so the photo on
/// screen, asked for after these, still comes first.
fn preload(library: &Library, view: &Viewer, gallery: &Gallery) {
    for steps in [1, -1] {
        let near = library.neighbour(view.at, steps).and_then(|at| library.catalog.get(at));
        if let Some(entry) = near.filter(|e| !e.is_video()) {
            gallery.want(&Key::full(entry));
        }
    }
}

const fn buttons(view: &Viewer, now: f64) -> [(&'static str, viewer::Msg); 7] {
    let playing = if view.slideshow.is_some() { "⏸ Stop" } else { "▶ Slideshow" };
    [
        ("⬅ Back", viewer::Msg::Close),
        ("◀", viewer::Msg::Step(-1)),
        ("▶", viewer::Msg::Step(1)),
        ("Fit", viewer::Msg::Zoom(Zoom::Fit)),
        ("100%", viewer::Msg::Zoom(Zoom::Scale(1.0))),
        (playing, viewer::Msg::Slideshow { now, interval: 4.0 }),
        ("Compare", viewer::Msg::Compare),
    ]
}

fn bar(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    let position = library.shown.iter().position(|&at| at == view.at).map_or(0, |p| p + 1);
    let name = library.catalog.get(view.at).map(Entry::name).unwrap_or_default();
    ui.horizontal(|ui| {
        let now = ui.input(|input| input.time);
        let picked: Vec<Msg> = buttons(view, now)
            .into_iter()
            .filter(|(label, _)| ui.button(*label).clicked())
            .map(|(_, msg)| msg.into())
            .collect();
        ui.label(muted(format!("{name}   {position} of {}", library.shown.len())));
        picked
    })
    .inner
}

/// Draws one photo; returns the scale at which it would fit.
fn draw(
    library: &Library,
    gallery: &Gallery,
    ui: &mut egui::Ui,
    (at, view): (usize, &Viewer),
    area: Rect,
) -> f32 {
    let Some(entry) = library.catalog.get(at) else { return 1.0 };
    let rotation = entry.meta.rotation;
    let texture = gallery.get(&Key::full(entry)).or_else(|| gallery.get(&Key::thumb(entry)));
    let Some(texture) = texture else {
        picture::placeholder(ui, area.shrink(40.0), if entry.is_video() { "▶ video" } else { "…" });
        return 1.0;
    };
    let fitted = picture::fit_scale(picture::turned(texture, rotation), area.size(), 1.0);
    let scale = match view.zoom {
        Zoom::Fit => fitted,
        Zoom::Scale(scale) => scale * full_size_ratio(entry, texture.resolution_vec2()),
    };
    let centre = area.center() + Vec2::new(view.pan.0, view.pan.1);
    let painter_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
    picture::paint(&painter_ui, texture, centre, scale, rotation);
    fitted / full_size_ratio(entry, texture.resolution_vec2())
}

/// How many photo pixels one texture pixel stands for, so 100% means the
/// photo's own size even while only a thumbnail is loaded.
fn full_size_ratio(entry: &Entry, texture: Vec2) -> f32 {
    let Some(shape) = entry.facts.shape else { return 1.0 };
    let longest = pixels(shape.width().max(shape.height()));
    let shown = texture.x.max(texture.y);
    if shown > 0.0 { longest / shown } else { 1.0 }
}

#[expect(clippy::cast_precision_loss, reason = "pixel counts far below 2^24")]
const fn pixels(count: u32) -> f32 {
    count as f32
}

fn gestures(response: &egui::Response, ui: &egui::Ui, fitted: f32) -> Vec<Msg> {
    let mut picked = Vec::new();
    if response.dragged() {
        let delta = response.drag_delta();
        picked.push(viewer::Msg::Pan(delta.x, delta.y).into());
    }
    let scroll =
        if response.hovered() { ui.input(|input| input.smooth_scroll_delta.y) } else { 0.0 };
    if scroll.abs() > 0.5 {
        picked.push(viewer::Msg::ZoomBy { factor: (scroll / 200.0).exp(), fitted }.into());
    }
    if response.double_clicked() {
        picked.push(viewer::Msg::Close.into());
    }
    picked
}
