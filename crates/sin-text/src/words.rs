//! Reading a line of text: split into words at the gaps in its ink, then
//! each word read by CRNN as lower-case letters and digits.
//!
//! The reader knows no space, so a line is split first. Its ink is told
//! from its background by Otsu's threshold, the ink being whichever side
//! has fewer spots; a gap with no ink as wide as a quarter of the text's
//! height splits two words.

use image::{GrayImage, Luma, imageops};

use crate::find::Area;
use sin_cast::{NearestFrom, SaturatingFrom};

/// The height the reader looks at.
pub(crate) const HEIGHT: u32 = 32;
/// The width the reader looks at: every word is stretched to it, as the
/// reader was taught.
pub(crate) const WIDTH: u32 = 100;
/// What the reader's answers stand for, after the blank.
const LETTERS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
/// How sure the reader must be of a word's letters, on average.
const SURE: f32 = 0.6;
/// The narrowest gap between words, as a part of the text's height.
const SPACE: f32 = 0.25;
/// A row with ink across more than this part of it is a rule or a frame,
/// not text.
const RULE: f32 = 0.9;

/// The words in a line's picture, as boxes in it, left to right.
pub(crate) fn words(line: &GrayImage) -> Vec<Area> {
    let (width, height) = line.dimensions();
    let ink = inked(line);
    let is_ink = |x: u32, y: u32| ink(line.get_pixel(x, y)[0]);
    let Some((top, bottom)) = text_rows((width, height), &is_ink) else { return Vec::new() };
    let tall = bottom - top + 1;
    let columns: Vec<bool> = (0..width).map(|x| (top..=bottom).any(|y| is_ink(x, y))).collect();
    let margin = tall * 3 / 20;
    let band = (top.saturating_sub(margin), (bottom + 1 + margin).min(height));
    let space = usize::saturating_from((f32::nearest_from(tall) * SPACE).ceil()).max(2);
    runs(&columns, space)
        .into_iter()
        .map(|(left, right)| Area { left, top: band.0, right, bottom: band.1 })
        .collect()
}

/// The first and last rows of a picture `width` by `height` with text in
/// them: some ink, but not so much as a rule.
fn text_rows(
    (width, height): (u32, u32),
    is_ink: &impl Fn(u32, u32) -> bool,
) -> Option<(u32, u32)> {
    let most = usize::saturating_from(f32::nearest_from(width) * RULE);
    let is_text = |y: &u32| (1..=most).contains(&(0..width).filter(|&x| is_ink(x, *y)).count());
    Some(((0..height).find(is_text)?, (0..height).rev().find(is_text)?))
}

/// Whether a grey level is ink in this picture: on the side of Otsu's
/// threshold with fewer spots.
fn inked(picture: &GrayImage) -> impl Fn(u8) -> bool + use<> {
    let threshold = otsu(picture);
    let dark = picture.pixels().filter(|Luma([level])| *level <= threshold).count();
    let dark_is_ink = dark * 2 <= picture.pixels().len();
    move |level| (level <= threshold) == dark_is_ink
}

/// The grey level that best splits the picture in two: Otsu's method.
fn otsu(picture: &GrayImage) -> u8 {
    let counts = histogram(picture);
    let total: u64 = counts.iter().sum();
    let sum: f64 =
        (0_u8..=255).zip(counts).map(|(level, n)| f64::from(level) * f64::nearest_from(n)).sum();
    let (mut below, mut below_sum, mut best, mut threshold) = (0_u64, 0.0, -1.0, 0_u8);
    for (level, count) in (0_u8..=255).zip(counts) {
        below += count;
        below_sum = f64::from(level).mul_add(f64::nearest_from(count), below_sum);
        let Some(spread) = between((below, below_sum), (total, sum)) else { continue };
        if spread > best {
            (best, threshold) = (spread, level);
        }
    }
    threshold
}

/// How far apart the levels below a split and those above it lie, from
/// the count and sum of those below and of all: Otsu's between-class
/// variance, unscaled. None when either side is empty.
fn between((below, below_sum): (u64, f64), (total, sum): (u64, f64)) -> Option<f64> {
    let above = total - below;
    if below == 0 || above == 0 {
        return None;
    }
    let (below, above) = (f64::nearest_from(below), f64::nearest_from(above));
    let (mean_below, mean_above) = (below_sum / below, (sum - below_sum) / above);
    Some(below * above * (mean_below - mean_above).powi(2))
}

/// How many spots of the picture have each grey level.
fn histogram(picture: &GrayImage) -> [u64; 256] {
    let mut counts = [0_u64; 256];
    for Luma([level]) in picture.pixels() {
        if let Some(count) = counts.get_mut(usize::from(*level)) {
            *count += 1;
        }
    }
    counts
}

/// The stretches of inked columns, joined across gaps narrower than
/// `space`, as left and right edges.
fn runs(columns: &[bool], space: usize) -> Vec<(u32, u32)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (x, _) in columns.iter().enumerate().filter(|(_, inked)| **inked) {
        match found.last_mut() {
            Some((_, right)) if x - *right < space => *right = x + 1,
            _ => found.push((x, x + 1)),
        }
    }
    let edge = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    found.into_iter().map(|(left, right)| (edge(left), edge(right))).collect()
}

/// A word's picture as the reader wants it: stretched to its size, with
/// grey levels from -1 to 1.
pub(crate) fn planes(word: &GrayImage) -> Option<Vec<f32>> {
    let (width, height) = word.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let scaled = imageops::resize(word, WIDTH, HEIGHT, imageops::FilterType::Triangle);
    Some(scaled.pixels().map(|Luma([level])| scaled_level(*level)).collect())
}

fn scaled_level(level: u8) -> f32 {
    (f32::from(level) - 127.5) / 127.5
}

/// The word in the reader's scores, step by step over its classes (the
/// blank, then [`LETTERS`]), if it is sure of it: the likeliest class at
/// each step, repeats and blanks dropped.
pub(crate) fn decode(scores: &[f32], classes: usize) -> Option<String> {
    let mut word = String::new();
    let (mut sureness, mut previous) = (Vec::new(), 0);
    for step in scores.chunks(classes) {
        let (best, chance) = likeliest(step);
        if best != 0 && best != previous {
            word.push(char::from(*LETTERS.get(best - 1)?));
            sureness.push(chance);
        }
        previous = best;
    }
    let sure = sureness.iter().sum::<f32>() / f32::nearest_from(sureness.len().max(1));
    (word.len() >= 2 && sure >= SURE).then_some(word)
}

/// The likeliest class at a step, and its chance.
fn likeliest(step: &[f32]) -> (usize, f32) {
    let highest = step.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let raised: Vec<f32> = step.iter().map(|score| (score - highest).exp()).collect();
    let total: f32 = raised.iter().sum();
    let best = raised.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(at, _)| at);
    (best, raised.get(best).copied().unwrap_or_default() / total)
}

#[cfg(test)]
mod tests;
