//! A pile: photos in white borders, tossed onto the collage at slight
//! angles in rows, each a little over its neighbours, with a soft shadow.

use image::{Rgba, RgbaImage, imageops};
use rayon::prelude::*;

use super::arrange::{Cell, grid};
use super::{byte, offset, whole};
use sin_imaging::develop::bilinear;

/// Turned no further than this either way, in degrees.
const TILT: i64 = 12;

/// Where a photo lands: the middle of it, its tilt, and its longest side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The middle of the photo, across and down, in pixels.
    pub centre: (f64, f64),
    /// How far the photo is turned, in degrees.
    pub tilt: f64,
    /// The photo's longest side, in pixels.
    pub side: u32,
}

/// Spots for `count` photos: a grid's spaces, each photo larger than its
/// space and nudged and tilted by its place in the pile, never at random,
/// so the same photos always make the same pile.
#[must_use]
pub fn spots(count: usize, size: (u32, u32)) -> Vec<Spot> {
    (0_i64..)
        .zip(grid(count, size, 0))
        .map(|(n, cell)| {
            let nudge = |length: u32, seed| f64::from(length) * wobble(n, seed, 8) / 100.0;
            let (x, y) = middle(cell);
            Spot {
                centre: (x + nudge(cell.width, 37), y + nudge(cell.height, 53)),
                tilt: wobble(n, 7, TILT),
                side: cell.width.max(cell.height) * 6 / 5,
            }
        })
        .collect()
}

/// A whole number from -`range` to `range`, the same every time for the
/// same photo `n` and `seed`.
fn wobble(n: i64, seed: i64, range: i64) -> f64 {
    let spread = (n * seed).rem_euclid(2 * range + 1) - range;
    i32::try_from(spread).map_or(0.0, f64::from)
}

fn middle(cell: Cell) -> (f64, f64) {
    (
        f64::from(cell.x) + f64::from(cell.width) / 2.0,
        f64::from(cell.y) + f64::from(cell.height) / 2.0,
    )
}

/// Lays the photos on `canvas` in order, later ones on top.
pub(super) fn lay(canvas: &mut RgbaImage, photos: &[RgbaImage], spots: &[Spot]) {
    let tossed: Vec<(RgbaImage, Spot)> = photos
        .par_iter()
        .zip(spots)
        .map(|(photo, spot)| (turned(&framed(photo, spot.side), spot.tilt), *spot))
        .collect();
    for (photo, spot) in tossed {
        let (x, y) = (
            spot.centre.0 - f64::from(photo.width()) / 2.0,
            spot.centre.1 - f64::from(photo.height()) / 2.0,
        );
        let drop = i64::from(spot.side / 80);
        imageops::overlay(canvas, &shadow(&photo), offset(x) + drop, offset(y) + drop);
        imageops::overlay(canvas, &photo, offset(x), offset(y));
    }
}

/// The photo scaled to `side` with a white border round it.
pub(super) fn framed(photo: &RgbaImage, side: u32) -> RgbaImage {
    let border = (side / 25).max(1);
    let inner = side.saturating_sub(2 * border).max(1);
    let scale = f64::from(inner) / f64::from(photo.width().max(photo.height()).max(1));
    let scaled = |length: u32| whole(f64::from(length) * scale).max(1);
    let small =
        sin_imaging::scale::resized_rgba(photo, scaled(photo.width()), scaled(photo.height()));
    let mut frame = RgbaImage::from_pixel(
        small.width() + 2 * border,
        small.height() + 2 * border,
        Rgba([255; 4]),
    );
    imageops::overlay(&mut frame, &small, i64::from(border), i64::from(border));
    frame
}

/// The picture turned by `degrees` about its middle, on a clear background
/// just big enough to hold it, with smooth edges.
pub(super) fn turned(picture: &RgbaImage, degrees: f64) -> RgbaImage {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    let width = whole(w.mul_add(cos.abs(), h * sin.abs()).ceil());
    let height = whole(w.mul_add(sin.abs(), h * cos.abs()).ceil());
    let (half_w, half_h) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
    RgbaImage::from_fn(width, height, |x, y| {
        let (dx, dy) = (f64::from(x) + 0.5 - half_w, f64::from(y) + 0.5 - half_h);
        let (sx, sy) = (dx.mul_add(cos, dy * sin) + w / 2.0, dy.mul_add(cos, -dx * sin) + h / 2.0);
        let edge = (sx.min(w - sx).min(sy).min(h - sy) + 0.5).clamp(0.0, 1.0);
        let mut pixel = bilinear(picture, sx - 0.5, sy - 0.5);
        pixel[3] *= edge;
        Rgba(pixel.map(byte))
    })
}

/// A dark, faint copy of the photo's outline.
fn shadow(photo: &RgbaImage) -> RgbaImage {
    RgbaImage::from_fn(photo.width(), photo.height(), |x, y| {
        Rgba([0, 0, 0, photo.get_pixel(x, y).0[3] / 3])
    })
}
