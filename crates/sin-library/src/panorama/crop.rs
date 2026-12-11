//! The part of the panorama kept: the largest upright rectangle that the
//! photos cover all of, so that no corner is left blank.

use super::fit::Similarity;
use super::lens::Lens;

/// The panorama may span no more than this many points of the anchor's
/// small cylinder, which only photos far out of line would.
const MOST: u64 = 60_000_000;

/// A photo's lens and where it lies on the panorama.
#[derive(Clone, Copy, Debug)]
pub(super) struct Laid {
    pub(super) lens: Lens,
    pub(super) place: Similarity,
}

/// An upright rectangle on the panorama, in pixels of the anchor's small
/// cylinder, from the middle of its top left pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub(super) left: f64,
    pub(super) top: f64,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// The box a photo spans on the panorama: left, top, right and bottom.
pub(super) fn bounds(laid: Laid) -> (f64, f64, f64, f64) {
    let outline = laid.lens.outline().into_iter().map(|point| laid.place.apply(point));
    outline.fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(left, top, right, bottom), (u, v)| {
        (left.min(u), top.min(v), right.max(u), bottom.max(v))
    })
}

/// The box a photo spans: left, top, right and bottom.
type Bounds = (f64, f64, f64, f64);

/// The largest rectangle all of which the photos cover, a pixel in from
/// its edges; none if there is none, or the photos spread too far.
pub(super) fn covered(photos: &[Laid]) -> Option<Area> {
    let boxes: Vec<Bounds> = photos.iter().map(|&laid| bounds(laid)).collect();
    let all = around(&boxes);
    let (left, top) = (all.0.floor(), all.1.floor());
    let (width, height) = (count(all.2.ceil() - left)?, count(all.3.ceil() - top)?);
    if u64::from(width) * u64::from(height) > MOST {
        return None;
    }
    let inverse: Vec<Similarity> = photos.iter().map(|laid| laid.place.inverse()).collect();
    let covers = |x: u32, y: u32| {
        let point = (left + f64::from(x), top + f64::from(y));
        (photos.iter().zip(&boxes).zip(&inverse))
            .any(|((laid, b), inverse)| holds(*laid, *b, *inverse, point))
    };
    let (x, y, across, down) = largest(width, height, covers)?;
    let (width, height) = (across.checked_sub(2)?, down.checked_sub(2)?);
    let (left, top) = (left + f64::from(x + 1), top + f64::from(y + 1));
    (width > 0 && height > 0).then_some(Area { left, top, width, height })
}

/// The box around all the boxes.
fn around(boxes: &[Bounds]) -> Bounds {
    boxes.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |all, b| {
        (all.0.min(b.0), all.1.min(b.1), all.2.max(b.2), all.3.max(b.3))
    })
}

/// Whether the photo, within its box, holds the point.
fn holds(laid: Laid, b: Bounds, inverse: Similarity, point: (f64, f64)) -> bool {
    (b.0..=b.2).contains(&point.0)
        && (b.1..=b.3).contains(&point.1)
        && laid.lens.holds(laid.lens.back(inverse.apply(point)))
}

/// The largest rectangle of a grid all of whose cells are covered: its
/// left, top, width and height. Row by row, each column's run of covered
/// cells ending there is a bar, and the largest rectangle under the bars
/// is found with a stack.
pub(super) fn largest(
    width: u32,
    height: u32,
    covers: impl Fn(u32, u32) -> bool + Sync,
) -> Option<(u32, u32, u32, u32)> {
    use rayon::prelude::*;
    let rows: Vec<Vec<bool>> =
        (0..height).into_par_iter().map(|y| (0..width).map(|x| covers(x, y)).collect()).collect();
    let mut bars = vec![0_u32; usize::try_from(width).ok()?];
    let mut best: Option<(u64, (u32, u32, u32, u32))> = None;
    for (y, row) in (0..).zip(&rows) {
        for (bar, &covered) in bars.iter_mut().zip(row) {
            *bar = if covered { *bar + 1 } else { 0 };
        }
        if let Some((area, (x, across, down))) =
            under(&bars).filter(|(area, _)| best.is_none_or(|b| *area > b.0))
        {
            best = Some((area, (x, y + 1 - down, across, down)));
        }
    }
    best.map(|(_, found)| found)
}

/// The largest rectangle under the bars: its area, left, width and height.
fn under(bars: &[u32]) -> Option<(u64, (u32, u32, u32))> {
    let mut stack: Vec<(u32, u32)> = Vec::new();
    let mut best: Option<(u64, (u32, u32, u32))> = None;
    for (x, &bar) in (0..).zip(bars.iter().chain([&0])) {
        let mut start = x;
        while let Some(&(left, tall)) = stack.last().filter(|(_, tall)| *tall >= bar) {
            stack.pop();
            let area = u64::from(x - left) * u64::from(tall);
            if tall > 0 && best.is_none_or(|b| area > b.0) {
                best = Some((area, (left, x - left, tall)));
            }
            start = left;
        }
        stack.push((start, bar));
    }
    best
}

/// A whole number of pixels, if a sensible one.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked to fit first")]
fn count(span: f64) -> Option<u32> {
    (span.is_finite() && span >= 1.0 && span < f64::from(u32::MAX)).then(|| span as u32 + 1)
}
