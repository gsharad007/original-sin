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

#[cfg(test)]
mod tests {
    use super::super::crop::Area;
    use super::super::fit::Similarity;
    use super::super::lens::Lens;
    use super::*;

    #[test]
    fn a_patch_holds_what_lies_in_it() {
        let patch = Patch { x: 10, y: 20, width: 5, height: 4 };
        assert!([(10, 20), (14, 20), (10, 23), (14, 23)].iter().all(|&at| patch.holds(at)));
        assert!(![(9, 20), (15, 20), (10, 19), (10, 24)].iter().any(|&at| patch.holds(at)));
    }

    #[test]
    fn a_patch_has_room_all_round_its_photo_and_starts_on_a_whole_unit() {
        let area = Area { left: -200.0, top: -100.0, width: 500, height: 300 };
        let plan = Plan { laid: vec![], gains: vec![], area, scale: 2.0, size: (1000, 600) };
        let lens = Lens::new((100, 60), None);
        let laid = |x, y| Laid { lens, place: Similarity { a: 1.0, b: 0.0, x, y } };
        let found = patch(&plan, laid(3.3, 7.7), 8).expect("inside");
        let (left, top, right, bottom) = bounds(laid(3.3, 7.7));
        // WHY: two pixels to one, the middle of the first of them a quarter before the area's
        for (at, edge) in [(found.x, 2.0 * (left + 200.0)), (found.y, 2.0 * (top + 100.0))] {
            let before = edge + 0.5 - 16.0 - f64::from(at);
            assert!(at % 8 == 0 && (0.0..9.0).contains(&before), "{at} for {edge}");
        }
        let ends =
            [(found.x + found.width, right + 200.0), (found.y + found.height, bottom + 100.0)];
        for (at, edge) in ends {
            let after = f64::from(at) - 2.0f64.mul_add(edge, 16.5);
            assert!((0.0..1.0).contains(&after), "{at} for {edge}");
        }
        assert_eq!(patch(&plan, laid(900.0, 0.0), 8), None, "to the right");
        assert_eq!(patch(&plan, laid(0.0, 900.0), 8), None, "below");
    }
}
