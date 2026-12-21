//! The crop box drawn over the photo in the viewer: drag inside to move it,
//! drag a corner or edge to resize it, drag outside to draw a new one. An
//! aspect, when chosen, holds its shape. Positions are fractions of the
//! picture as drawn, turned back to the photo before the user's quarter
//! turns only when the crop is saved.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use sin_cast::NearestFrom;
use sin_catalog::Rotation;
use sin_catalog::develop::Crop;

/// The smallest crop, as a fraction of each side.
const SMALLEST: f32 = 0.02;
/// How near a corner or edge a press must be to grab it, in points.
const REACH: f32 = 12.0;

/// A box in fractions of the picture as drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Frame {
    const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self { left, top, right, bottom }
    }

    pub(super) fn width(self) -> f32 {
        self.right - self.left
    }

    pub(super) fn height(self) -> f32 {
        self.bottom - self.top
    }

    fn contains(self, (x, y): (f32, f32)) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }

    fn on(self, rect: Rect) -> Rect {
        let at = |x: f32, y: f32| rect.min + Vec2::new(x * rect.width(), y * rect.height());
        Rect::from_min_max(at(self.left, self.top), at(self.right, self.bottom))
    }
}

/// A point on the picture as drawn, turned back to the photo before the
/// user's quarter turns.
pub(super) fn unturn((u, v): (f32, f32), turns: u8) -> (f32, f32) {
    let (x, y) = Rotation::quarter_turns(turns).unturn_point((f64::from(u), f64::from(v)));
    (f32::nearest_from(x), f32::nearest_from(y))
}

/// A point on the photo before the user's quarter turns, as drawn after.
pub(super) fn turn((x, y): (f32, f32), turns: u8) -> (f32, f32) {
    let (u, v) = Rotation::quarter_turns(turns).turn_point((f64::from(x), f64::from(y)));
    (f32::nearest_from(u), f32::nearest_from(v))
}

const fn spanning(a: (f32, f32), b: (f32, f32)) -> Frame {
    Frame::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

pub(super) fn from_crop(crop: Crop, turns: u8) -> Frame {
    let [left, top, right, bottom] = crop.edges().map(f32::nearest_from);
    spanning(turn((left, top), turns), turn((right, bottom), turns))
}

pub(super) fn to_crop(frame: Frame, turns: u8) -> Option<Crop> {
    let low = unturn((frame.left, frame.top), turns);
    let high = unturn((frame.right, frame.bottom), turns);
    let photo = spanning(low, high);
    let [left, top, right, bottom] = [photo.left, photo.top, photo.right, photo.bottom]
        .map(|edge| f64::from(edge.clamp(0.0, 1.0)));
    Crop::new(left, top, right, bottom)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Handle {
    Move,
    New,
    /// The corner held, by whether it is on the right and at the bottom.
    Corner(bool, bool),
    Left,
    Right,
    Top,
    Bottom,
}

/// What a press at `point` takes hold of; `reach` is how near counts, in
/// fractions across and down.
pub(super) fn grab_at(frame: Frame, point: (f32, f32), reach: (f32, f32)) -> Handle {
    let (x, y) = point;
    let across = (frame.top - reach.1..=frame.bottom + reach.1).contains(&y);
    let down = (frame.left - reach.0..=frame.right + reach.0).contains(&x);
    let column = near_edge(x, (frame.left, frame.right), reach.0);
    let row = near_edge(y, (frame.top, frame.bottom), reach.1);
    match (column, row) {
        (Some(right), Some(bottom)) => Handle::Corner(right, bottom),
        (Some(right), None) if across => side(right, Handle::Left, Handle::Right),
        (None, Some(bottom)) if down => side(bottom, Handle::Top, Handle::Bottom),
        _ if frame.contains(point) => Handle::Move,
        _ => Handle::New,
    }
}

/// Whether `at` is within `reach` of the far edge (true) or the near one
/// (false), the far edge first; none if of neither.
fn near_edge(at: f32, (low, high): (f32, f32), reach: f32) -> Option<bool> {
    let near = |edge: f32| (at - edge).abs() <= reach;
    if near(high) { Some(true) } else { near(low).then_some(false) }
}

/// The handle on the far side if `far`, else the one on the near side.
const fn side(far: bool, low: Handle, high: Handle) -> Handle {
    if far { high } else { low }
}

/// A grab in progress: what was held, the box then, and where the press was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grab {
    pub handle: Handle,
    pub start: Frame,
    pub press: (f32, f32),
}

/// The box after dragging to `point`. `ratio` is width over height in
/// fractions, when the shape is held.
pub(super) fn dragged(grab: Grab, point: (f32, f32), ratio: Option<f32>) -> Frame {
    let point = (point.0.clamp(0.0, 1.0), point.1.clamp(0.0, 1.0));
    let start = grab.start;
    match (grab.handle, ratio) {
        (Handle::Move, _) => moved(start, (point.0 - grab.press.0, point.1 - grab.press.1)),
        (Handle::New, _) => spanned(grab.press, point, ratio),
        (Handle::Corner(right, bottom), _) => {
            let anchor =
                (pick(right, start.left, start.right), pick(bottom, start.top, start.bottom));
            spanned(anchor, point, ratio)
        }
        (_, Some(_)) => {
            let right = (grab.press.0 - start.left) > (start.right - grab.press.0);
            let bottom = (grab.press.1 - start.top) > (start.bottom - grab.press.1);
            dragged(Grab { handle: Handle::Corner(right, bottom), ..grab }, point, ratio)
        }
        (edge, None) => edged(start, edge, point),
    }
}

const fn pick(far: bool, low: f32, high: f32) -> f32 {
    if far { low } else { high }
}

fn moved(start: Frame, (dx, dy): (f32, f32)) -> Frame {
    let dx = dx.clamp(-start.left, 1.0 - start.right);
    let dy = dy.clamp(-start.top, 1.0 - start.bottom);
    Frame::new(start.left + dx, start.top + dy, start.right + dx, start.bottom + dy)
}

fn edged(start: Frame, edge: Handle, (x, y): (f32, f32)) -> Frame {
    let mut frame = start;
    match edge {
        Handle::Left => frame.left = x.min(start.right - SMALLEST),
        Handle::Right => frame.right = x.max(start.left + SMALLEST),
        Handle::Top => frame.top = y.min(start.bottom - SMALLEST),
        _ => frame.bottom = y.max(start.top + SMALLEST),
    }
    frame
}

/// A box from a fixed corner towards `point`, held to `ratio` and inside
/// the picture.
fn spanned(anchor: (f32, f32), point: (f32, f32), ratio: Option<f32>) -> Frame {
    let (sx, sy) = ((point.0 - anchor.0).signum(), (point.1 - anchor.1).signum());
    let room = (pick(sx < 0.0, anchor.0, 1.0 - anchor.0), pick(sy < 0.0, anchor.1, 1.0 - anchor.1));
    let mut width = (point.0 - anchor.0).abs().clamp(SMALLEST, room.0.max(SMALLEST));
    let mut height = (point.1 - anchor.1).abs().clamp(SMALLEST, room.1.max(SMALLEST));
    if let Some(ratio) = ratio {
        if width / height > ratio { width = height * ratio } else { height = width / ratio }
    }
    let corner = (sx.mul_add(width, anchor.0), sy.mul_add(height, anchor.1));
    let frame = spanning(anchor, corner);
    Frame::new(frame.left.max(0.0), frame.top.max(0.0), frame.right.min(1.0), frame.bottom.min(1.0))
}

/// The largest box of `ratio` inside `frame`, about its centre.
pub(super) fn conformed(frame: Frame, ratio: f32) -> Frame {
    let (width, height) = if frame.width() / frame.height() > ratio {
        (frame.height() * ratio, frame.height())
    } else {
        (frame.width(), frame.width() / ratio)
    };
    let (cx, cy) = (frame.left.midpoint(frame.right), frame.top.midpoint(frame.bottom));
    Frame::new(cx - width / 2.0, cy - height / 2.0, cx + width / 2.0, cy + height / 2.0)
}

/// Handles the press, drag and release on the drawn picture, and draws the
/// box: the photo outside dimmed, thirds lines inside. Returns the new box
/// while it is being dragged.
pub(super) fn overlay(
    ui: &egui::Ui,
    response: &egui::Response,
    drawn: Rect,
    frame: Frame,
    ratio: Option<f32>,
) -> Option<Frame> {
    let id = response.id.with("crop-grab");
    let at =
        |pos: Pos2| ((pos.x - drawn.min.x) / drawn.width(), (pos.y - drawn.min.y) / drawn.height());
    let pointer = response.interact_pointer_pos().map(at);
    let origin = ui.input(|input| input.pointer.press_origin()).map(at);
    if response.drag_started()
        && let Some(press) = origin.map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
    {
        let reach = (REACH / drawn.width(), REACH / drawn.height());
        let grab = Grab { handle: grab_at(frame, press, reach), start: frame, press };
        ui.data_mut(|data| data.insert_temp(id, grab));
    }
    let grab: Option<Grab> = ui.data(|data| data.get_temp(id));
    let moved = grab.zip(pointer).filter(|_| response.dragged()).map(|(g, p)| dragged(g, p, ratio));
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<Grab>(id));
    }
    paint(ui, drawn, moved.unwrap_or(frame));
    moved
}

fn paint(ui: &egui::Ui, drawn: Rect, frame: Frame) {
    let painter = ui.painter_at(drawn);
    let inside = frame.on(drawn);
    shade(&painter, drawn, inside);
    let thin = Stroke::new(1.0, Color32::from_white_alpha(110));
    for third in [1.0 / 3.0, 2.0 / 3.0] {
        let x = inside.width().mul_add(third, inside.left());
        let y = inside.height().mul_add(third, inside.top());
        painter.line_segment([egui::pos2(x, inside.top()), egui::pos2(x, inside.bottom())], thin);
        painter.line_segment([egui::pos2(inside.left(), y), egui::pos2(inside.right(), y)], thin);
    }
    painter.rect_stroke(inside, 0.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
    for corner in
        [inside.left_top(), inside.right_top(), inside.left_bottom(), inside.right_bottom()]
    {
        painter.circle_filled(corner, 5.0, Color32::WHITE);
    }
}

/// Dims the photo outside the box.
fn shade(painter: &egui::Painter, drawn: Rect, inside: Rect) {
    let shade = Color32::from_black_alpha(150);
    for outside in [
        Rect::from_min_max(drawn.min, egui::pos2(drawn.max.x, inside.min.y)),
        Rect::from_min_max(egui::pos2(drawn.min.x, inside.max.y), drawn.max),
        Rect::from_min_max(
            egui::pos2(drawn.min.x, inside.min.y),
            egui::pos2(inside.min.x, inside.max.y),
        ),
        Rect::from_min_max(
            egui::pos2(inside.max.x, inside.min.y),
            egui::pos2(drawn.max.x, inside.max.y),
        ),
    ] {
        painter.rect_filled(outside, 0.0, shade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Frame, b: Frame) -> bool {
        [(a.left, b.left), (a.top, b.top), (a.right, b.right), (a.bottom, b.bottom)]
            .iter()
            .all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn turning_and_turning_back_meet() {
        for turns in 0..4 {
            for point in [(0.0, 0.0), (1.0, 0.0), (0.25, 0.75)] {
                let (x, y) = unturn(turn(point, turns), turns);
                assert!((x - point.0).abs() < 1e-6 && (y - point.1).abs() < 1e-6, "{turns}");
            }
        }
        assert_eq!(turn((0.0, 0.0), 1), (1.0, 0.0), "a right turn takes top left to top right");
        let crop = Crop::new(0.1, 0.2, 0.5, 0.9).expect("crop");
        for turns in 0..4 {
            assert_eq!(to_crop(from_crop(crop, turns), turns), Some(crop));
        }
    }

    #[test]
    fn presses_take_hold_of_what_is_under_them() {
        let frame = Frame::new(0.2, 0.2, 0.8, 0.8);
        let reach = (0.02, 0.02);
        assert_eq!(grab_at(frame, (0.21, 0.79), reach), Handle::Corner(false, true));
        assert_eq!(grab_at(frame, (0.8, 0.5), reach), Handle::Right);
        assert_eq!(grab_at(frame, (0.2, 0.5), reach), Handle::Left);
        assert_eq!(grab_at(frame, (0.5, 0.19), reach), Handle::Top);
        assert_eq!(grab_at(frame, (0.5, 0.81), reach), Handle::Bottom);
        assert_eq!(grab_at(frame, (0.5, 0.5), reach), Handle::Move);
        assert_eq!(grab_at(frame, (0.05, 0.5), reach), Handle::New);
        assert_eq!(grab_at(frame, (0.8, 0.95), reach), Handle::New, "beyond the edge's span");
    }

    #[test]
    fn dragging_moves_resizes_and_draws_inside_the_picture() {
        let start = Frame::new(0.2, 0.2, 0.6, 0.6);
        let grab = |handle, press| Grab { handle, start, press };
        let moved = dragged(grab(Handle::Move, (0.4, 0.4)), (0.9, 0.5), None);
        assert!(close(moved, Frame::new(0.6, 0.3, 1.0, 0.7)), "stops at the edge");
        let wider = dragged(grab(Handle::Right, (0.6, 0.4)), (0.7, 0.9), None);
        assert!(close(wider, Frame::new(0.2, 0.2, 0.7, 0.6)));
        let flipped = dragged(grab(Handle::Left, (0.2, 0.4)), (0.9, 0.4), None);
        assert!(close(flipped, Frame::new(0.58, 0.2, 0.6, 0.6)), "never inside out");
        let corner = dragged(grab(Handle::Corner(true, true), (0.6, 0.6)), (0.1, 0.1), None);
        assert!(close(corner, Frame::new(0.1, 0.1, 0.2, 0.2)), "the far corner stays put");
        let fresh = dragged(grab(Handle::New, (0.5, 0.5)), (1.4, -0.2), None);
        assert!(close(fresh, Frame::new(0.5, 0.0, 1.0, 0.5)));
    }

    #[test]
    fn a_held_shape_is_kept_while_dragging() {
        let start = Frame::new(0.2, 0.2, 0.6, 0.6);
        let grab = Grab { handle: Handle::New, start, press: (0.1, 0.1) };
        let square = dragged(grab, (0.9, 0.4), Some(1.0));
        assert!((square.width() - square.height()).abs() < 1e-6);
        let edge = Grab { handle: Handle::Right, start, press: (0.6, 0.55) };
        let held = dragged(edge, (0.8, 0.9), Some(2.0));
        assert!((held.width() / held.height() - 2.0).abs() < 1e-4, "edges pull a corner");
        let fitted = conformed(Frame::new(0.0, 0.0, 1.0, 0.5), 1.0);
        assert!(close(fitted, Frame::new(0.25, 0.0, 0.75, 0.5)));
        let narrow = conformed(Frame::new(0.0, 0.0, 0.5, 1.0), 1.0);
        assert!(close(narrow, Frame::new(0.0, 0.25, 0.5, 0.75)));
    }
}
