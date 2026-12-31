//! Baseline JPEGs, written on every core.
//!
//! The picture is worked in bands of rows, each of which a decoder can
//! start on afresh, so that they are made side by side. Its codes are made
//! for the picture at hand: shorter than the standard's example codes that
//! most programs write, they save about a twentieth of the file at the
//! same quality. Colour is kept at full size.

use image::{DynamicImage, RgbImage, RgbaImage};
use rayon::prelude::*;
use sin_cast::SaturatingFrom;

mod bits;
mod blocks;
mod codes;
mod tokens;

use blocks::{Raster, Scales, ZIGZAG};
use codes::Codes;
use tokens::Tokens;

/// How many rows of blocks make a band.
const BAND: usize = 8;
/// The most blocks of a colour a band can have.
const MOST: usize = 65_535;

/// The picture as a JPEG of this quality, from 1 to 100, without what it
/// may have to see through. Empty if it has no pixels, or a side is over
/// 65,535 of them, more than a JPEG can have.
#[must_use]
pub fn encoded(picture: &DynamicImage, quality: u8) -> Vec<u8> {
    let size = (picture.width(), picture.height());
    let (Ok(width @ 1..), Ok(height @ 1..)) = (u16::try_from(size.0), u16::try_from(size.1)) else {
        return Vec::new();
    };
    let size = (width, height);
    let rgb = |picture: &RgbImage| written(picture.as_raw().as_chunks::<3>().0, size, quality);
    let rgba = |picture: &RgbaImage| written(picture.as_raw().as_chunks::<4>().0, size, quality);
    match picture {
        DynamicImage::ImageRgb8(picture) => rgb(picture),
        DynamicImage::ImageRgba8(picture) => rgba(picture),
        other => rgb(&other.to_rgb8()),
    }
}

/// Pixels whose first three values are red, green and blue as a JPEG.
fn written<const N: usize>(pixels: &[[u8; N]], size: (u16, u16), quality: u8) -> Vec<u8> {
    let raster = Raster { pixels, width: usize::from(size.0) };
    let across = raster.width.div_ceil(8);
    let rows = band_rows(across);
    let steps = steps(quality);
    let scales = Scales::new(&steps);
    let bands: Vec<&[[u8; N]]> = pixels.chunks(rows * 8 * raster.width).collect();
    let bands: Vec<Tokens> = bands
        .into_par_iter()
        .map(|pixels| scales.tokens(&Raster { pixels, width: raster.width }))
        .collect();
    let codes = Codes::of(&bands);
    let written: Vec<Vec<u8>> = bands.par_iter().map(|band| bits::written(band, &codes)).collect();
    let mut file = opened(size, &steps, &codes);
    segment(&mut file, 0xDD, &[&short(rows * across)]);
    segment(&mut file, 0xDA, &[&[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]]);
    joined(&mut file, &written);
    file
}

/// How many rows of blocks, each `across` of them, make a band.
fn band_rows(across: usize) -> usize {
    BAND.min(MOST / across)
}

/// Everything before the picture itself: that this is a JPEG, how finely
/// each frequency is kept, the size, and the codes.
fn opened(size: (u16, u16), steps: &[[u8; 64]; 2], codes: &Codes) -> Vec<u8> {
    let mut file = vec![0xFF, 0xD8];
    segment(&mut file, 0xE0, &[b"JFIF\0", &[1, 2, 0, 0, 1, 0, 1, 0, 0]]);
    let [light, colour] = steps;
    segment(&mut file, 0xDB, &[&[0], light, &[1], colour]);
    let ([left, right], [top, bottom]) = (size.0.to_be_bytes(), size.1.to_be_bytes());
    let parts = [1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1];
    segment(&mut file, 0xC0, &[&[8, top, bottom, left, right, 3], &parts]);
    for (table, place) in codes.tables().iter().zip([0x00, 0x10, 0x01, 0x11]) {
        segment(&mut file, 0xC4, &[&[place], table]);
    }
    file
}

/// A segment of a JPEG file: its marker, its length and what it holds.
fn segment(file: &mut Vec<u8>, marker: u8, parts: &[&[u8]]) {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    file.extend([0xFF, marker]);
    file.extend(short(length + 2));
    file.extend(parts.concat());
}

fn short(value: usize) -> [u8; 2] {
    u16::saturating_from(value).to_be_bytes()
}

/// The bands one after another, a restart marker between each two.
fn joined(file: &mut Vec<u8>, bands: &[Vec<u8>]) {
    file.reserve(bands.iter().map(Vec::len).sum());
    for (band, marker) in bands.iter().zip((0xD0..=0xD7).cycle()) {
        file.extend(band);
        file.extend([0xFF, marker]);
    }
    if let Some(last) = file.last_mut() {
        *last = 0xD9;
    }
}

/// The standard's example of how coarsely each frequency of brightness can
/// be kept without it showing, at a quality of 50.
#[rustfmt::skip]
const LIGHT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61,
    12, 12, 14, 19, 26, 58, 60, 55,
    14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62,
    18, 22, 37, 56, 68, 109, 103, 77,
    24, 35, 55, 64, 81, 104, 113, 92,
    49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103, 99,
];

/// As [`LIGHT`], of colour, for the four slowest frequencies each way.
const COLOUR: [[u8; 4]; 4] =
    [[17, 18, 24, 47], [18, 21, 26, 66], [24, 26, 56, 99], [47, 66, 99, 99]];

/// As [`COLOUR`], for every faster one.
const FAST_COLOUR: u8 = 99;

/// How coarse this quality is, in hundredths of that of 50.
const fn scale(quality: u32) -> u32 {
    match quality {
        0..50 => 5000 / quality,
        _ => 200 - quality * 2,
    }
}

/// How coarsely each frequency is kept at this quality, in the file's
/// order, scaled as every program scales it.
fn steps(quality: u8) -> [[u8; 64]; 2] {
    let scale = scale(u32::from(quality.clamp(1, 100)));
    let scaled = |step: u8| u8::saturating_from(((u32::from(step) * scale + 50) / 100).max(1));
    let colour = |at: usize| COLOUR.get(at / 8).and_then(|row| row.get(at % 8)).copied();
    let light = ZIGZAG.map(|at| LIGHT.get(at).copied().map_or(1, scaled));
    [light, ZIGZAG.map(|at| scaled(colour(at).unwrap_or(FAST_COLOUR)))]
}

#[cfg(test)]
mod tests;
