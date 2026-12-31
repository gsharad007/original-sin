//! The part of the panorama that each photo is drawn on.

use sin_cast::SaturatingFrom;

use super::crop::{Laid, bounds};
use super::render::Plan;

/// A photo's part of the panorama: its corner and size, in the panorama's
/// pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Patch {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Patch {
    pub(super) fn holds(&self, (x, y): (u32, u32)) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// The photo's part of the panorama, with room around it for the blend,
/// its corner on a pixel of every scale; none if it falls outside.
pub(super) fn patch(plan: &Plan, laid: Laid, unit: u32) -> Option<Patch> {
    let (left, top, right, bottom) = bounds(laid);
    let to = |at: f64, start: f64| (at - start + 0.5).mul_add(plan.scale, -0.5);
    let room = f64::from(2 * unit);
    let (width, height) = (f64::from(plan.size.0), f64::from(plan.size.1));
    let x = (to(left, plan.area.left) - room).floor().clamp(0.0, width);
    let y = (to(top, plan.area.top) - room).floor().clamp(0.0, height);
    let right = (to(right, plan.area.left) + room).ceil().clamp(0.0, width);
    let bottom = (to(bottom, plan.area.top) + room).ceil().clamp(0.0, height);
    let (x, y) = (pixels(x) / unit * unit, pixels(y) / unit * unit);
    let (right, bottom) = (pixels(right), pixels(bottom));
    (right > x && bottom > y).then_some(Patch { x, y, width: right - x, height: bottom - y })
}

pub(super) fn pixels(value: f64) -> u32 {
    u32::saturating_from(value.max(0.0))
}
