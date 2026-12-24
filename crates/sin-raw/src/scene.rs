//! A made-up scene seen by a made-up camera: the readings its sensor makes
//! and the JPEG it would make of them, for tests of the camera formats and
//! the fit.

use image::{DynamicImage, Rgb, RgbImage};

use super::filter::Pattern;
use sin_cast::SaturatingFrom;

/// The sensor's size, and the JPEG's, which is half of it.
pub(crate) const WIDE: usize = 128;
pub(crate) const LONG: usize = 96;

/// The commonest filter: red, green, green and blue.
pub(crate) const BAYER: Pattern = Pattern::Bayer([[0, 1], [1, 2]]);

/// Colours of the blocks below the grey ramp, linear sRGB.
const BLOCKS: [[f64; 3]; 8] = [
    [0.60, 0.08, 0.05],
    [0.08, 0.45, 0.06],
    [0.05, 0.10, 0.55],
    [0.55, 0.50, 0.06],
    [0.06, 0.40, 0.45],
    [0.45, 0.08, 0.40],
    [0.30, 0.18, 0.10],
    [0.12, 0.12, 0.12],
];

/// The scene at a place, in linear sRGB: a ramp of greys across the top
/// quarter, coloured blocks below, darker row by row.
pub(crate) fn scene(x: usize, y: usize) -> [f64; 3] {
    if y < LONG / 4 {
        let level = 0.01 + 0.75 * f64::from(u32::try_from(x).unwrap_or(0)) / 127.0;
        return [level; 3];
    }
    let shade = [1.0, 0.6, 0.3][((y - LONG / 4) * 3 / (LONG * 3 / 4)).min(2)];
    BLOCKS[x * 8 / WIDE].map(|v| v * shade)
}

/// What the camera's colours of a scene's are: through a matrix unlike
/// sRGB's, under light far from white.
pub(crate) fn seen(colour: [f64; 3]) -> [f64; 3] {
    const CAMERA: [[f64; 3]; 3] = [[0.62, 0.30, 0.08], [0.18, 0.70, 0.12], [0.04, 0.28, 0.68]];
    const LIGHT: [f64; 3] = [0.55, 1.0, 0.75];
    std::array::from_fn(|c| LIGHT[c] * (0..3).map(|k| CAMERA[c][k] * colour[k]).sum::<f64>())
}

/// The sensor's readings of the scene through `pattern`, from `black` to
/// `white`, with `edge` covered columns on the left reading black.
pub(crate) fn readings(pattern: Pattern, (black, white): (f64, f64), edge: usize) -> Vec<u16> {
    let width = WIDE + edge;
    (0..width * LONG)
        .map(|at| {
            let (x, y) = (at % width, at / width);
            let light = if x < edge {
                0.0
            } else {
                seen(scene(x - edge, y)).get(pattern.colour(x, y)).copied().unwrap_or_default()
            };
            u16::saturating_from(light.mul_add(white - black, black).round())
        })
        .collect()
}

/// The JPEG the camera made, half the sensor's size: the scene in sRGB.
pub(crate) fn look() -> RgbImage {
    let (width, height) =
        (u32::try_from(WIDE / 2).unwrap_or(1), u32::try_from(LONG / 2).unwrap_or(1));
    RgbImage::from_fn(width, height, |x, y| {
        let colour = scene(usize::saturating_from(x) * 2, usize::saturating_from(y) * 2);
        Rgb(colour.map(|v| level(srgb(v))))
    })
}

fn srgb(v: f64) -> f64 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055f64.mul_add(v.powf(1.0 / 2.4), -0.055) }
}

fn level(v: f64) -> u8 {
    u8::saturating_from((v * 255.0).round().clamp(0.0, 255.0))
}

/// The file developed with the camera's JPEG as its look, the JPEG being
/// as big as the sensor and given at half its size.
pub(crate) fn developed(bytes: &[u8]) -> Option<DynamicImage> {
    let size = (u32::try_from(WIDE).ok()?, u32::try_from(LONG).ok()?);
    crate::develop(bytes, None, || Some(crate::Look { picture: look(), size }))
}

/// How far the file, developed, is from the camera's JPEG, once it is
/// checked to develop at the JPEG's size.
pub(crate) fn jpeg_miss(bytes: &[u8]) -> u8 {
    let picture = developed(bytes).expect("develops");
    assert_eq!((picture.width(), picture.height()), (128, 96), "as big as the JPEG");
    miss(&picture)
}

/// How far a developed picture is from the camera's JPEG: the largest
/// difference, in levels of 255, between the middles of their patches of
/// 8 by 8 sensor pixels, which keeps clear of the blur any demosaicing
/// leaves at the edges between blocks.
pub(crate) fn miss(picture: &DynamicImage) -> u8 {
    let (made, look) = (picture.to_rgb8(), look());
    let average = |image: &RgbImage, (x, y): (u32, u32), side: u32, c: usize| -> f64 {
        let sum: u32 = (0..side * side)
            .map(|k| u32::from(image.get_pixel(x + k % side, y + k / side)[c]))
            .sum();
        f64::from(sum) / f64::from(side * side)
    };
    let mut worst = 0.0_f64;
    for (x, y, c) in (0..16).flat_map(|x| (0..12).flat_map(move |y| (0..3).map(move |c| (x, y, c))))
    {
        let difference = average(&made, (x * 8 + 2, y * 8 + 2), 4, c)
            - average(&look, (x * 4 + 1, y * 4 + 1), 2, c);
        worst = worst.max(difference.abs());
    }
    level(worst / 255.0)
}
