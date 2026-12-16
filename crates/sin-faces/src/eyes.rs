//! Whether a face's eyes are open, judged from the pixels round each eye.
//!
//! An open eye shows a dark iris and pupil, a round patch several rows
//! tall between the lids. A shut eye shows skin with a thin dark line of
//! lashes, and sometimes the thin crease above it. So each eye is cut out
//! level and at one size, its darkest pixels are found, and the eye is
//! open if they make a block of rows at least as tall as a narrowed iris.

use image::RgbImage;

use crate::Found;
use crate::align::sample;

/// The distance between the eyes, in pixels, each face is scaled to.
const SPAN: f32 = 100.0;
/// Half the width and height of the patch looked at round each eye, at
/// that scale: wide enough for the iris, low enough to leave out the brow.
const HALF_WIDE: i32 = 12;
const HALF_HIGH: i32 = 13;
/// The fewest rows of iris an open eye shows at that scale. Open eyes
/// in the test portraits show 9 to 13; shut ones 3 to 6, the line of
/// lashes spread a little by the scaling of a small face.
const OPEN_ROWS: usize = 8;
/// Eyes nearer than this in the picture are too small to judge.
const SMALLEST_SPAN: f32 = 24.0;
/// Below this much difference between light and dark round the eye
/// there is nothing to judge by.
const LEAST_CONTRAST: f32 = 24.0;

/// Whether the face's eyes look open; `None` when the face is too small,
/// too flat or too turned away to tell. Shut means both eyes look shut,
/// so a wink or one eye in shadow does not count.
#[must_use]
pub fn eyes_open(picture: &RgbImage, face: &Found) -> Option<bool> {
    let [right, left] = [face.marks[0], face.marks[1]];
    let span = (left[0] - right[0]).hypot(left[1] - right[1]);
    if span < SMALLEST_SPAN {
        return None;
    }
    let along = [(left[0] - right[0]) / span, (left[1] - right[1]) / span];
    let both = [right, left].map(|centre| eye_open(picture, centre, along, span / SPAN));
    match both {
        [Some(false), Some(false)] => Some(false),
        [None, None] => None,
        _ => Some(true),
    }
}

/// Whether one eye looks open, from a level patch round its centre.
fn eye_open(picture: &RgbImage, centre: [f32; 2], along: [f32; 2], scale: f32) -> Option<bool> {
    let patch = cut(picture, centre, along, scale);
    let mut sorted = patch.clone();
    sorted.sort_by(f32::total_cmp);
    let darkest = sorted[sorted.len() / 20];
    let lightest = sorted[sorted.len() * 9 / 10];
    if lightest - darkest < LEAST_CONTRAST {
        return None;
    }
    let dark = 0.4_f32.mul_add(lightest - darkest, darkest);
    Some(tallest_block(&patch, dark) >= OPEN_ROWS)
}

/// The patch's grey levels, row by row, upright to the eye line.
fn cut(picture: &RgbImage, [x, y]: [f32; 2], [ax, ay]: [f32; 2], scale: f32) -> Vec<f32> {
    let rows = -HALF_HIGH..=HALF_HIGH;
    let points = rows.flat_map(|row| (-HALF_WIDE..=HALF_WIDE).map(move |column| (column, row)));
    points
        .map(|(column, row)| {
            let (u, v) = (whole(column) * scale, whole(row) * scale);
            let at = [ax.mul_add(u, -(ay * v)) + x, ay.mul_add(u, ax * v) + y];
            let [red, green, blue] = sample(picture, at[0], at[1]).0.map(f32::from);
            0.114f32.mul_add(blue, 0.299f32.mul_add(red, 0.587 * green))
        })
        .collect()
}

#[expect(clippy::cast_precision_loss, reason = "patch offsets of a dozen pixels")]
const fn whole(offset: i32) -> f32 {
    offset as f32
}

/// The most rows in a row that are a quarter or more dark.
fn tallest_block(patch: &[f32], dark: f32) -> usize {
    let width = usize::try_from(2 * HALF_WIDE + 1).unwrap_or(1);
    let inked = patch.chunks(width).map(|row| row.iter().filter(|&&grey| grey < dark).count());
    let (mut tallest, mut run) = (0, 0);
    for count in inked {
        run = if count * 4 >= width { run + 1 } else { 0 };
        tallest = tallest.max(run);
    }
    tallest
}

#[cfg(test)]
mod tests;
