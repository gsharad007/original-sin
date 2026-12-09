//! The tone curve: a square to drag points about in. A press away from the
//! points adds one; a double or right click takes one away.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use sin_catalog::develop::{Adjust, Curve, Develop};

use super::{adjust, send, tucked};
use crate::app::Msg;
use crate::app::library::retouch as edit;

/// How near a press must be to a point to take hold of it, in points.
const GRAB: f32 = 10.0;

/// A point being dragged: the others stay still, and it moves only between
/// its neighbours.
#[derive(Clone)]
struct Held {
    others: Vec<[u8; 2]>,
    range: (u8, u8),
    last: Option<Curve>,
}

impl Held {
    /// Takes the point under `level`, or adds one there.
    fn grab(curve: &Curve, near: Option<usize>, level: [u8; 2]) -> Self {
        let mut knots = curve.knots();
        let index = near.unwrap_or_else(|| {
            let at = knots.iter().position(|k| k[0] > level[0]).unwrap_or(knots.len());
            knots.insert(at, level);
            at
        });
        let input = knots[index][0];
        knots.remove(index);
        let range = match input {
            0 | u8::MAX => (input, input),
            _ => {
                let left = knots.iter().rev().find(|k| k[0] < input).map_or(0, |k| k[0]);
                let right = knots.iter().find(|k| k[0] > input).map_or(u8::MAX, |k| k[0]);
                (left.saturating_add(1).min(input), right.saturating_sub(1).max(input))
            }
        };
        Self { others: knots, range, last: None }
    }

    fn moved(&self, [input, output]: [u8; 2]) -> Curve {
        let input = input.clamp(self.range.0, self.range.1);
        Curve::new(self.others.iter().copied().chain([[input, output]]))
    }
}

pub(super) fn show(recipe: &Develop, ui: &mut egui::Ui) -> Vec<Msg> {
    tucked("Curve", ui, |ui| {
        let mut picked = editor(&recipe.curve, ui);
        let reset = ui.add_enabled(!recipe.curve.is_straight(), egui::Button::new("Reset curve"));
        picked.extend(reset.clicked().then(|| adjust(Adjust::Curve(Curve::default()))));
        picked
    })
}

fn editor(curve: &Curve, ui: &mut egui::Ui) -> Vec<Msg> {
    let side = ui.available_width().clamp(120.0, 240.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
    paint(curve, rect, ui);
    let origin = ui.input(|input| input.pointer.press_origin());
    if response.drag_started()
        && let Some(at) = origin.or_else(|| response.interact_pointer_pos())
    {
        let held = Held::grab(curve, nearest(&curve.knots(), rect, at), level(rect, at));
        ui.data_mut(|data| data.insert_temp(response.id, held));
    }
    let mut picked = dragged(rect, &response, ui);
    picked.extend(removed(curve, rect, &response));
    picked
}

/// A double or right click on a point takes it away.
fn removed(curve: &Curve, rect: Rect, response: &egui::Response) -> Option<Msg> {
    if !(response.double_clicked() || response.secondary_clicked()) {
        return None;
    }
    let index = nearest(curve.points(), rect, response.interact_pointer_pos()?)?;
    let mut points = curve.points().to_vec();
    points.remove(index);
    Some(adjust(Adjust::Curve(Curve::new(points))))
}

/// The point held follows the pointer, shown at once and saved when let go.
fn dragged(rect: Rect, response: &egui::Response, ui: &egui::Ui) -> Vec<Msg> {
    let id = response.id;
    let Some(mut held) = ui.data(|data| data.get_temp::<Held>(id)) else { return Vec::new() };
    let mut picked = Vec::new();
    if let Some(at) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        let moved = held.moved(level(rect, at));
        picked.push(send(edit::Msg::Preview(Adjust::Curve(moved.clone()))));
        held.last = Some(moved);
        ui.data_mut(|data| data.insert_temp(id, held.clone()));
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<Held>(id));
        picked.extend(held.last.map(|last| adjust(Adjust::Curve(last))));
    }
    picked
}

/// Where a point of the curve is drawn.
fn place(rect: Rect, [input, output]: [f64; 2]) -> Pos2 {
    let (x, y) = (single(input), single(output));
    Pos2::new(x.mul_add(rect.width(), rect.left()), y.mul_add(-rect.height(), rect.bottom()))
}

#[expect(clippy::cast_possible_truncation, reason = "a fraction of the square")]
const fn single(value: f64) -> f32 {
    value as f32
}

/// The input and output levels under a position.
fn level(rect: Rect, at: Pos2) -> [u8; 2] {
    let x = (at.x - rect.left()) / rect.width();
    let y = (rect.bottom() - at.y) / rect.height();
    [x, y].map(byte)
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped first")]
fn byte(fraction: f32) -> u8 {
    (fraction.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The point nearest `at`, if one is near enough to take hold of.
fn nearest(points: &[[u8; 2]], rect: Rect, at: Pos2) -> Option<usize> {
    let distance = |point: &[u8; 2]| place(rect, point.map(|v| f64::from(v) / 255.0)).distance(at);
    let (index, point) =
        points.iter().enumerate().min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))?;
    (distance(point) <= GRAB).then_some(index)
}

fn paint(curve: &Curve, rect: Rect, ui: &egui::Ui) {
    let painter = ui.painter_at(rect.expand(6.0));
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let faint = Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.4));
    for quarter in [0.25, 0.5, 0.75] {
        painter.vline(place(rect, [quarter, 0.0]).x, rect.y_range(), faint);
        painter.hline(rect.x_range(), place(rect, [0.0, quarter]).y, faint);
    }
    painter.line_segment([rect.left_bottom(), rect.right_top()], faint);
    let line = (0..=64).map(|step| f64::from(step) / 64.0);
    let line: Vec<Pos2> = line.map(|input| place(rect, [input, curve.at(input)])).collect();
    let strong = visuals.strong_text_color();
    painter.add(Shape::line(line, Stroke::new(2.0, strong)));
    for knot in curve.knots() {
        let at = place(rect, knot.map(|v| f64::from(v) / 255.0));
        painter.circle(at, 4.0, Color32::from_gray(30), Stroke::new(1.5, strong));
    }
}
