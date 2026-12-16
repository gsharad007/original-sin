//! The full-size viewer: fit or zoom, drag to pan, wheel to zoom, arrows to
//! step, Space for a slideshow and C to compare up to four photos, zoomed
//! and panned together. While editing, the photo shows its edits as they
//! are made, and the crop and red-eye brushes work on it. Videos play
//! here, with their sound, and can be trimmed.

use eframe::egui::{self, Color32, CursorIcon, Rect, Sense, Stroke, TextureHandle, Vec2};
use sin_catalog::{Develop, Entry};

use super::{crop, faces, keys, muted, picture};
use crate::app::Msg;
use crate::app::library::retouch::{self, Brush};
use crate::app::library::{self as library, Library, Viewer, Zoom, viewer};
use crate::gallery::{Gallery, Key};
use sin_cast::NearestFrom;

/// Where a photo was drawn, for the brushes.
struct Drawn {
    /// The scale at which the photo would fit.
    fitted: f32,
    /// The picture on screen, after the user's quarter turns.
    rect: Option<Rect>,
    /// The picture's own size, before turning.
    size: Vec2,
    turns: u8,
}

/// The bar above the picture: sorting through's while it runs, else the
/// viewer's own.
fn top_bar(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    match &library.sorting {
        Some(sorting) => super::sorting::bar(library, sorting, ui),
        None => bar(library, view, ui),
    }
}

pub(super) fn show(
    library: &Library,
    view: &Viewer,
    gallery: &Gallery,
    ui: &mut egui::Ui,
) -> Vec<Msg> {
    let mut picked = top_bar(library, view, ui);
    let area = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(area, Sense::click_and_drag());
    preload(library, view, gallery);
    let panes = panes(area, 1 + view.compare.len());
    let Some((&first, others)) = panes.split_first() else { return picked };
    let main = draw(library, gallery, ui, (view.at, view), first);
    for (&other, &pane) in view.compare.iter().zip(others) {
        draw(library, gallery, ui, (other, view), pane);
    }
    picked.extend(handled(library, view, (&response, &main, first), ui));
    picked.extend(outlines(library, view.at, &main, &response, ui));
    if library.catalog.get(view.at).is_some_and(Entry::is_video) {
        picked.extend(super::video::controls(library, gallery, first, ui));
    }
    picked.extend(keys::viewer(library, main.fitted, ui));
    picked.extend(view.slideshow.and_then(|show| advance(show.next_at, ui)));
    picked
}

/// What the pointer does on the photo: the brush in hand, else panning
/// and zooming, and while sorting, swiping.
fn handled(
    library: &Library,
    view: &Viewer,
    (response, main, pane): (&egui::Response, &Drawn, Rect),
    ui: &egui::Ui,
) -> Vec<Msg> {
    if let Some(brush) = library.retouch.brush {
        return brushed(library, brush, response, main, ui);
    }
    let mut picked = gestures(response, ui, main.fitted);
    if library.sorting.is_some() {
        picked.extend(super::sorting::swipe(view, pane, response, ui));
    }
    picked
}

fn outlines(
    library: &Library,
    at: usize,
    main: &Drawn,
    response: &egui::Response,
    ui: &egui::Ui,
) -> Option<Msg> {
    let rect = main.rect.filter(|_| library.faces.boxes && library.retouch.brush.is_none())?;
    let recipe = library.shown_develop(at);
    let drawn = faces::Drawn { size: main.size, turns: main.turns, recipe: &recipe, rect };
    faces::outlines(library, at, &drawn, response, ui)
}

/// The next slide once its time has come.
fn advance(next_at: f64, ui: &egui::Ui) -> Option<Msg> {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    let now = ui.input(|input| input.time);
    (now >= next_at).then(|| viewer::Msg::Advance(now).into())
}

/// What to draw for a photo: the video's picture as it plays, else the
/// photo with its edits, else its thumbnail while that loads.
fn picture_of<'a>(
    library: &Library,
    gallery: &'a Gallery,
    (at, view): (usize, &Viewer),
    recipe: &Develop,
) -> Option<&'a TextureHandle> {
    let entry = library.catalog.get(at)?;
    let playing = gallery
        .video
        .as_ref()
        .filter(|showing| at == view.at && Some(&showing.path) == library.video_in_view().as_ref());
    let full = Key::full_with(entry, recipe.clone());
    playing
        .and_then(|showing| showing.texture.as_ref())
        .or_else(|| gallery.get(&full))
        .or_else(|| gallery.get(&Key::thumb(entry)))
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
    let playing = if view.slideshow.is_some() { "\u{23f8} Stop" } else { "\u{25b6} Slideshow" };
    [
        ("\u{2b05} Back", viewer::Msg::Close),
        ("\u{25c0}", viewer::Msg::Step(-1)),
        ("\u{25b6}", viewer::Msg::Step(1)),
        ("Fit", viewer::Msg::Zoom(Zoom::Fit)),
        ("100%", viewer::Msg::Zoom(Zoom::Scale(1.0))),
        (playing, viewer::Msg::Slideshow { now, interval: 4.0 }),
        ("Compare", viewer::Msg::Compare),
    ]
}

fn bar(library: &Library, view: &Viewer, ui: &mut egui::Ui) -> Vec<Msg> {
    let standing = library.shown_for(view.at);
    let position = library.shown.iter().position(|&at| at == standing).map_or(0, |p| p + 1);
    let name = library.catalog.get(view.at).map(Entry::name).unwrap_or_default();
    ui.horizontal(|ui| {
        let now = ui.input(|input| input.time);
        let picked: Vec<Msg> = buttons(view, now)
            .into_iter()
            .filter(|(label, _)| ui.button(*label).clicked())
            .map(|(_, msg)| msg.into())
            .collect();
        let mut picked = picked;
        picked.extend(face_boxes(library, ui));
        picked.extend(stack(library, view.at, ui));
        let total = crate::text::count(library.shown.len());
        ui.label(muted(format!("{name}   {} of {total}", crate::text::count(position))));
        picked
    })
    .inner
}

/// Showing or hiding the boxes around faces.
fn face_boxes(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let boxes = ui.selectable_label(library.faces.boxes, "Faces").on_hover_text("N");
    boxes.clicked().then(|| library::faces::Msg::Boxes(!library.faces.boxes).into())
}

/// One button for each file of the photo's stack: the JPEG, the RAW and
/// the Live Photo's video, which plays when chosen.
fn stack(library: &Library, at: usize, ui: &mut egui::Ui) -> Vec<Msg> {
    let members = library.catalog.stacks().members(at);
    if members.len() < 2 || library.separate_pairs {
        return Vec::new();
    }
    let mut picked = Vec::new();
    for member in members {
        let Some(entry) = library.catalog.get(member) else { continue };
        let live = sin_catalog::stacks::part(entry) == Some(sin_catalog::Part::Live);
        let label = if live { "Live".to_owned() } else { extension(entry) };
        let hover = format!("Show {}", entry.name());
        if ui.selectable_label(member == at, label).on_hover_text(hover).clicked() && member != at {
            picked.push(viewer::Msg::Partner(member).into());
            picked.extend(live.then(|| library::video::Msg::Play(0.0).into()));
        }
    }
    picked
}

fn extension(entry: &Entry) -> String {
    let extension = entry.path().extension().map(|e| e.to_string_lossy().to_uppercase());
    match extension.as_deref() {
        Some("JPG") => "JPEG".to_owned(),
        other => other.unwrap_or_default().to_owned(),
    }
}

/// Draws one photo with the edits the viewer shows for it.
fn draw(
    library: &Library,
    gallery: &Gallery,
    ui: &mut egui::Ui,
    (at, view): (usize, &Viewer),
    area: Rect,
) -> Drawn {
    let nothing = Drawn { fitted: 1.0, rect: None, size: Vec2::ZERO, turns: 0 };
    let Some(entry) = library.catalog.get(at) else { return nothing };
    let (rotation, recipe) = (entry.meta.rotation, library.shown_develop(at));
    let Some(texture) = picture_of(library, gallery, (at, view), &recipe) else {
        picture::placeholder(ui, area.shrink(40.0), if entry.is_video() { "" } else { "\u{2026}" });
        return nothing;
    };
    let size = texture.resolution_vec2();
    let ratio = full_size_ratio(entry, &recipe, size);
    let fitted = picture::fit_scale(picture::turned(texture, rotation), area.size(), 1.0);
    let scale = match view.zoom {
        Zoom::Fit => fitted,
        Zoom::Scale(scale) => scale * ratio,
    };
    let centre = area.center() + Vec2::new(view.pan.0, view.pan.1);
    let painter_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
    picture::paint(&painter_ui, texture, centre, scale, rotation);
    let rect = Rect::from_center_size(centre, picture::turned(texture, rotation) * scale);
    Drawn { fitted: fitted / ratio, rect: Some(rect), size, turns: rotation.turns() }
}

/// How many photo pixels one texture pixel stands for, so 100% means the
/// photo's own size even while only a thumbnail is loaded, or a crop.
fn full_size_ratio(entry: &Entry, recipe: &Develop, texture: Vec2) -> f32 {
    let Some(shape) = entry.facts.shape else { return 1.0 };
    let (width, height) = (pixels(shape.width()), pixels(shape.height()));
    let [left, top, right, bottom] = recipe.mapping(1.0, 1.0).crop().map(fraction);
    let (across, down) = (right - left, bottom - top);
    let landscape = texture.x / across >= texture.y / down;
    let (width, height) =
        if landscape == (width >= height) { (width, height) } else { (height, width) };
    let longest = (width * across).max(height * down);
    let shown = texture.x.max(texture.y);
    if shown > 0.0 { longest / shown } else { 1.0 }
}

fn fraction(value: f64) -> f32 {
    f32::nearest_from(value)
}

/// The crop box, or the brush in use, over the photo being edited.
fn brushed(
    library: &Library,
    brush: Brush,
    response: &egui::Response,
    drawn: &Drawn,
    ui: &egui::Ui,
) -> Vec<Msg> {
    let Some(rect) = drawn.rect.filter(|r| r.width() > 1.0 && r.height() > 1.0) else {
        return Vec::new();
    };
    match brush {
        Brush::Crop => cropping(library, response, (rect, drawn.turns), ui),
        Brush::RedEye | Brush::Heal | Brush::Clone | Brush::Focal => {
            marks(library, drawn, rect, ui);
            pressed(library, brush, response, (drawn, rect), ui).into_iter().collect()
        }
        Brush::Radial | Brush::Graduated => {
            drawing(brush, response, (drawn, rect), ui).into_iter().collect()
        }
        Brush::Neutral => {
            pressed(library, brush, response, (drawn, rect), ui).into_iter().collect()
        }
    }
}

fn cropping(
    library: &Library,
    response: &egui::Response,
    (rect, turns): (Rect, u8),
    ui: &egui::Ui,
) -> Vec<Msg> {
    let Some(crop) = library.retouch.crop else { return Vec::new() };
    let frame = crop::from_crop(crop, turns);
    let shape = (f64::from(rect.width()), f64::from(rect.height()));
    let ratio =
        library.retouch.aspect.ratio(shape).map(|r| fraction(r) * rect.height() / rect.width());
    let mut picked = Vec::new();
    let off = ratio.filter(|&r| (frame.width() / frame.height() - r).abs() > 0.01 * r);
    if let Some(ratio) = off.filter(|_| !response.dragged()) {
        picked.extend(crop::to_crop(crop::conformed(frame, ratio), turns));
    }
    if let Some(moved) = crop::overlay(ui, response, rect, frame, ratio) {
        picked.extend(crop::to_crop(moved, turns));
    }
    picked.into_iter().map(|crop| retouch::Msg::DrawCrop(crop).into()).collect()
}

/// A circle the size of the brush follows the pointer; a click presses
/// there.
fn pressed(
    library: &Library,
    brush: Brush,
    response: &egui::Response,
    (drawn, rect): (&Drawn, Rect),
    ui: &egui::Ui,
) -> Option<Msg> {
    let size = match brush {
        Brush::Focal => library
            .current()
            .and_then(|at| library.catalog.get(at)?.meta.develop.effects.focal)
            .map_or(retouch::FOCAL_SIZE, |spot| spot.parts()[2]),
        // WHY: a small ring, as the colour is read from a few pixels
        Brush::Neutral => 0.01,
        _ => f64::from(library.retouch.spot) / 100.0,
    };
    let radius = fraction(size) * rect.width().min(rect.height());
    if let Some(hover) = response.hover_pos().filter(|p| rect.contains(*p)) {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        ui.painter().circle_stroke(hover, radius, Stroke::new(1.5, Color32::WHITE));
    }
    let press =
        response.interact_pointer_pos().filter(|p| response.clicked() && rect.contains(*p))?;
    let on = ((press.x - rect.min.x) / rect.width(), (press.y - rect.min.y) / rect.height());
    let (x, y) = crop::unturn(on, drawn.turns);
    let point = (f64::from(x), f64::from(y));
    let shown = (f64::from(drawn.size.x), f64::from(drawn.size.y));
    Some(retouch::Msg::Press { point, shown }.into())
}

/// Where a position on screen falls on the photo before the user's
/// quarter turns, as fractions; outside the photo too.
fn on_photo(at: egui::Pos2, (drawn, rect): (&Drawn, Rect)) -> (f64, f64) {
    let on = ((at.x - rect.min.x) / rect.width(), (at.y - rect.min.y) / rect.height());
    let (x, y) = crop::unturn(on, drawn.turns);
    (f64::from(x), f64::from(y))
}

/// A drag draws a radial or graduated area, its outline following the
/// pointer; letting go adds it.
fn drawing(
    brush: Brush,
    response: &egui::Response,
    (drawn, rect): (&Drawn, Rect),
    ui: &egui::Ui,
) -> Option<Msg> {
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    let (start, end) = dragged_line(response, ui)?;
    sketch(brush, (start, end), rect, ui);
    if !response.drag_stopped() {
        return None;
    }
    let (from, to) = (on_photo(start, (drawn, rect)), on_photo(end, (drawn, rect)));
    let shown = (f64::from(drawn.size.x), f64::from(drawn.size.y));
    Some(retouch::Msg::Drawn { from, to, shown }.into())
}

/// Where a drag started and where the pointer is, kept from frame to
/// frame, and forgotten once it is let go.
fn dragged_line(response: &egui::Response, ui: &egui::Ui) -> Option<(egui::Pos2, egui::Pos2)> {
    let id = response.id.with("drawing");
    if response.drag_started()
        && let Some(start) = ui.input(|input| input.pointer.press_origin())
    {
        ui.data_mut(|data| data.insert_temp(id, (start, start)));
    }
    let (start, mut end) = ui.data(|data| data.get_temp::<(egui::Pos2, egui::Pos2)>(id))?;
    if let Some(at) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        end = at;
        ui.data_mut(|data| data.insert_temp(id, (start, end)));
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<(egui::Pos2, egui::Pos2)>(id));
    }
    Some((start, end))
}

/// The outline of an area being drawn: a circle, or the lines where a
/// graduated change starts and ends.
fn sketch(brush: Brush, (start, end): (egui::Pos2, egui::Pos2), rect: Rect, ui: &egui::Ui) {
    let painter = ui.painter_at(rect);
    let line = Stroke::new(1.5, Color32::WHITE);
    if brush == Brush::Radial {
        painter.circle_stroke(start, start.distance(end), line);
        return;
    }
    let along = end - start;
    let across = Vec2::new(-along.y, along.x).normalized() * rect.width().max(rect.height());
    for at in [start, end] {
        painter.line_segment([at - across, at + across], line);
    }
    painter.line_segment([start, end], Stroke::new(1.0, Color32::from_white_alpha(160)));
}

/// The patches already made, and the part the clone brush copies from,
/// marked on the photo so the user sees what is done.
fn marks(library: &Library, drawn: &Drawn, rect: Rect, ui: &egui::Ui) {
    let Some(at) = library.current() else { return };
    let recipe = library.shown_develop(at);
    let upright =
        if drawn.turns % 2 == 1 { (rect.height(), rect.width()) } else { rect.size().into() };
    let size = (f64::from(upright.0), f64::from(upright.1));
    let screen = |(x, y): (f64, f64)| {
        let (u, v) = crop::turn((fraction(x / size.0), fraction(y / size.1)), drawn.turns);
        rect.min + Vec2::new(u * rect.width(), v * rect.height())
    };
    let thin = Stroke::new(1.0, Color32::from_white_alpha(160));
    for patch in &recipe.patches {
        let [x, y, radius] = recipe.placed_circle(patch.spot, size);
        ui.painter().circle_stroke(screen((x, y)), fraction(radius), thin);
    }
    let Some(source) = library.retouch.source else { return };
    let (u, v) = recipe.place_point(source.parts().into(), recipe.camera_shape(size.0, size.1));
    cross(screen((u * size.0, v * size.1)), ui);
}

/// A small cross where the clone brush copies from.
fn cross(at: egui::Pos2, ui: &egui::Ui) {
    let line = Stroke::new(2.0, Color32::WHITE);
    ui.painter().line_segment([at - Vec2::X * 8.0, at + Vec2::X * 8.0], line);
    ui.painter().line_segment([at - Vec2::Y * 8.0, at + Vec2::Y * 8.0], line);
}

fn pixels(count: u32) -> f32 {
    f32::nearest_from(count)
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
