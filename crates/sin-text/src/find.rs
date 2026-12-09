//! Where text is: the detector's map of how likely each spot is text,
//! gathered into lines.
//!
//! The detector (DB, from PP-OCRv3) marks a shrunk core of each line of
//! text. Spots likely enough to be text are joined with their neighbours;
//! each patch sure enough on average is a line, grown back to the size of
//! its text as the detector was taught: by its area times 1.5 over its
//! edge.

use image::{RgbImage, imageops};

/// The side of the square the detector looks at.
pub(crate) const SIDE: usize = 640;
/// How likely a spot must be text to count.
const LIKELY: f32 = 0.3;
/// How sure, on average, a patch must be to count as a line.
const SURE: f32 = 0.6;
/// How much a line's core is grown back to its text.
const GROW: f32 = 1.5;
/// Patches smaller than this, in spots, are noise.
const SPECK: usize = 12;
/// The colour averages and spreads the detector learnt from, blue first,
/// as it was fed.
const MEAN: [f32; 3] = [0.406, 0.456, 0.485];
const SPREAD: [f32; 3] = [0.225, 0.224, 0.229];

/// A box in a picture: left, top, right and bottom edges, the right and
/// bottom ones outside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) left: u32,
    pub(crate) top: u32,
    pub(crate) right: u32,
    pub(crate) bottom: u32,
}

impl Area {
    pub(crate) const fn width(self) -> u32 {
        self.right - self.left
    }

    pub(crate) const fn height(self) -> u32 {
        self.bottom - self.top
    }
}

/// The picture, scaled so its longer side fits the detector's square and
/// set in its top left corner, as blue, green and red planes centred on
/// what the detector learnt from; and the scale.
#[expect(clippy::cast_precision_loss, reason = "picture sides far below 2^24")]
pub(crate) fn planes(picture: &RgbImage) -> Option<(Vec<f32>, f32)> {
    let (width, height) = picture.dimensions();
    let longer = width.max(height);
    if width == 0 || height == 0 {
        return None;
    }
    let side = u32::try_from(SIDE).ok()?;
    let fit = |length: u32| (u64::from(length) * u64::from(side) / u64::from(longer)).max(1);
    let (across, down) = (u32::try_from(fit(width)).ok()?, u32::try_from(fit(height)).ok()?);
    let scaled = imageops::resize(picture, across, down, imageops::FilterType::Triangle);
    let mut planes = vec![0.0_f32; 3 * SIDE * SIDE];
    for (x, y, pixel) in scaled.enumerate_pixels() {
        let at = y as usize * SIDE + x as usize;
        for plane in 0..3 {
            let value = f32::from(pixel[2 - plane]) / 255.0;
            planes[plane * SIDE * SIDE + at] = (value - MEAN[plane]) / SPREAD[plane];
        }
    }
    Some((planes, side as f32 / longer as f32))
}

/// A patch of the map: its box, in spots, and how sure it is on average.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Patch {
    area: Area,
    spots: usize,
    sure: f32,
}

/// The lines of text in a map of `SIDE` by `SIDE` spots, in the picture
/// it was made from at `scale`, largest first.
pub(crate) fn lines(map: &[f32], scale: f32, picture: (u32, u32)) -> Vec<Area> {
    let mut lines: Vec<Area> = patches(map)
        .into_iter()
        .filter(|patch| patch.spots >= SPECK && patch.sure >= SURE)
        .filter_map(|patch| grown(patch.area, scale, picture))
        .collect();
    lines.sort_by_key(|area| std::cmp::Reverse(area.width() * area.height()));
    lines
}

/// Every patch of neighbouring spots likely to be text.
fn patches(map: &[f32]) -> Vec<Patch> {
    let mut seen = vec![false; map.len()];
    let mut found = Vec::new();
    for start in 0..map.len().min(SIDE * SIDE) {
        if seen[start] || map[start] < LIKELY {
            continue;
        }
        seen[start] = true;
        found.push(flood(map, &mut seen, start));
    }
    found
}

/// The patch that holds the spot at `start`, marking its spots seen.
#[expect(clippy::cast_precision_loss, reason = "a patch has at most SIDE squared spots")]
fn flood(map: &[f32], seen: &mut [bool], start: usize) -> Patch {
    let (mut left, mut top, mut right, mut bottom) = (SIDE, SIDE, 0, 0);
    let (mut spots, mut total) = (0, 0.0);
    let mut waiting = vec![start];
    while let Some(at) = waiting.pop() {
        let (x, y) = (at % SIDE, at / SIDE);
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
        (spots, total) = (spots + 1, total + map[at]);
        for near in neighbours(at).into_iter().flatten() {
            if !seen[near] && map[near] >= LIKELY {
                seen[near] = true;
                waiting.push(near);
            }
        }
    }
    let edge = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let area = Area { left: edge(left), top: edge(top), right: edge(right), bottom: edge(bottom) };
    Patch { area, spots, sure: total / spots as f32 }
}

/// The spots left, right, above and below a spot, where the map has them.
const fn neighbours(at: usize) -> [Option<usize>; 4] {
    let (x, y) = (at % SIDE, at / SIDE);
    [
        if x > 0 { Some(at - 1) } else { None },
        if x + 1 < SIDE { Some(at + 1) } else { None },
        if y > 0 { Some(at - SIDE) } else { None },
        if y + 1 < SIDE { Some(at + SIDE) } else { None },
    ]
}

/// A line's core grown back to its text, in the picture, inside it.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "spots and pixels far below 2^24, rounded and kept at or above nought"
)]
fn grown(core: Area, scale: f32, (width, height): (u32, u32)) -> Option<Area> {
    let (across, down) = (core.width() as f32, core.height() as f32);
    let by = across * down * GROW / (2.0 * (across + down));
    let edge = |spot: f32, limit: u32| ((spot / scale).round().max(0.0) as u32).min(limit);
    let area = Area {
        left: edge(core.left as f32 - by, width),
        top: edge(core.top as f32 - by, height),
        right: edge(core.right as f32 + by, width),
        bottom: edge(core.bottom as f32 + by, height),
    };
    (area.width() > 1 && area.height() > 1).then_some(area)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map with these boxes, in spots, at this likelihood.
    fn map(boxes: &[(Area, f32)]) -> Vec<f32> {
        let mut map = vec![0.0; SIDE * SIDE];
        for (area, likely) in boxes {
            for y in area.top..area.bottom {
                for x in area.left..area.right {
                    map[y as usize * SIDE + x as usize] = *likely;
                }
            }
        }
        map
    }

    const fn area(left: u32, top: u32, right: u32, bottom: u32) -> Area {
        Area { left, top, right, bottom }
    }

    #[test]
    fn sure_patches_are_lines_grown_back_into_the_picture() {
        let wide = area(100, 100, 300, 110);
        let small = area(10, 10, 40, 16);
        let unsure = area(400, 400, 500, 420);
        let speck = area(600, 600, 602, 602);
        let spots = map(&[(wide, 0.9), (small, 0.8), (unsure, 0.4), (speck, 0.9)]);
        let found = lines(&spots, 0.5, (1280, 1280));
        assert_eq!(found.len(), 2, "{found:?}");
        let by = 200.0 * 10.0 * GROW / (2.0 * 210.0);
        let left = f64::from((100.0 - by) / 0.5);
        assert!((f64::from(found[0].left) - left).abs() <= 0.5, "grown, then scaled up");
        assert!(found[0].width() > found[1].width(), "largest first");
        let edge = lines(&map(&[(area(0, 0, 20, 8), 0.9)]), 1.0, (20, 8));
        assert_eq!(edge, [area(0, 0, 20, 8)], "kept inside the picture");
    }

    #[test]
    fn a_picture_is_set_in_the_corner_of_the_square_and_scaled_to_fit() {
        let wide = RgbImage::from_pixel(1280, 640, image::Rgb([255, 0, 0]));
        let (levels, scale) = planes(&wide).expect("planes");
        assert!((scale - 0.5).abs() < f32::EPSILON);
        let red = (1.0 - MEAN[2]) / SPREAD[2];
        assert!((levels[2 * SIDE * SIDE] - red).abs() < 1e-5, "red is the last plane");
        let below = 2 * SIDE * SIDE + 400 * SIDE;
        assert!((levels[below] - 0.0).abs() < f32::EPSILON, "the rest is left empty");
        assert!(planes(&RgbImage::new(0, 5)).is_none());
    }
}
