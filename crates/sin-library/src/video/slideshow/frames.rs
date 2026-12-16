//! A slideshow's frames. Each photo is drawn once onto a card the size of
//! the frame, or a little larger when it zooms, over a blurred and
//! darkened copy of itself that fills the space it leaves. Each frame is
//! then taken from the one or two cards on screen.

use std::borrow::Cow;

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{DynamicImage, RgbaImage, imageops};

use crate::collage::filled;

/// How much larger than the frame a zooming card is drawn: the zoom goes
/// between showing all of it and showing the frame's size of it.
pub(super) const ZOOM: f64 = 1.1;
/// How bright the blurred copy behind a photo is.
const DIM: f32 = 0.4;
/// The blurred copy is drawn this many times smaller, then enlarged.
const SHRINK: u32 = 8;
/// How soft the blurred copy is, in its small pixels.
const SOFTNESS: f32 = 3.0;
/// How long the first photo takes to come out of black, in seconds.
const FADE_IN: f64 = 0.5;
/// How long the last photo takes to go to black, in seconds.
const FADE_OUT: f64 = 1.0;
/// The longest a crossfade lasts, in seconds; shorter for quick slides.
const CROSSFADE: f64 = 1.0;

/// One photo, drawn ready to be shown.
#[derive(Clone)]
pub(super) struct Card {
    /// Red, green and blue bytes, row by row.
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Whether it zooms in rather than out; `None` when it keeps still.
    pub zoom: Option<bool>,
}

/// The photo on a card for a frame of `size`, zooming in, out or not.
pub(super) fn card(photo: &RgbaImage, size: (u32, u32), zoom: Option<bool>) -> Card {
    let (width, height) = card_size(size, zoom.is_some());
    let mut canvas = background(photo, (width, height));
    let fitted = fitted(photo, (width, height));
    let (left, top) = ((width - fitted.width()) / 2, (height - fitted.height()) / 2);
    imageops::overlay(&mut canvas, &fitted, i64::from(left), i64::from(top));
    let pixels = DynamicImage::ImageRgba8(canvas).into_rgb8().into_raw();
    Card { pixels, width, height, zoom }
}

/// How large a card is, in pixels.
pub(super) fn card_size((width, height): (u32, u32), zooms: bool) -> (u32, u32) {
    if zooms { (larger(width), larger(height)) } else { (width, height) }
}

fn larger(side: u32) -> u32 {
    pixels((f64::from(side) * ZOOM).round())
}

/// The photo filling the card, blurred and darkened.
fn background(photo: &RgbaImage, (width, height): (u32, u32)) -> RgbaImage {
    let small = filled(photo, (width / SHRINK).max(1), (height / SHRINK).max(1));
    let mut soft = imageops::blur(&small, SOFTNESS);
    for pixel in soft.pixels_mut() {
        let [red, green, blue, _] = pixel.0;
        pixel.0 = [dim(red), dim(green), dim(blue), u8::MAX];
    }
    crate::scale::resized_rgba(&soft, width, height)
}

fn dim(value: u8) -> u8 {
    byte(f32::from(value) * DIM)
}

/// The whole photo, as large as fits on the card.
fn fitted(photo: &RgbaImage, (width, height): (u32, u32)) -> RgbaImage {
    let (across, down) = (f64::from(photo.width().max(1)), f64::from(photo.height().max(1)));
    let scale = (f64::from(width) / across).min(f64::from(height) / down);
    let (fit_w, fit_h) = (pixels((across * scale).round()), pixels((down * scale).round()));
    crate::scale::resized_rgba(photo, fit_w.clamp(1, width), fit_h.clamp(1, height))
}

/// How a slideshow's photos follow each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Timing {
    /// How long each photo is shown, in seconds.
    pub seconds: f64,
    /// How long one photo takes to fade into the next; none for a cut.
    pub fade: f64,
}

impl Timing {
    pub(super) fn new(seconds: u32, fade: bool) -> Self {
        let seconds = f64::from(seconds.max(1));
        let fade = if fade { CROSSFADE.min(seconds / 2.0) } else { 0.0 };
        Self { seconds, fade }
    }
}

/// A card a frame shows: which, from the photo of this slide (-1 the one
/// before, 0 this one, 1 the next), how far through its time on screen it
/// is, from 0 to 1, and how much of the frame is its.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Layer {
    pub offset: i8,
    pub progress: f64,
    pub weight: f64,
}

/// The cards shown `at` seconds into a slide, given whether there is a
/// photo before it and one after: the slide's own, and near its ends the
/// one it fades from or into.
pub(super) fn layers(timing: Timing, at: f64, (before, after): (bool, bool)) -> Vec<Layer> {
    let half = timing.fade / 2.0;
    let progress = |offset: i8| {
        let start = f64::from(offset).mul_add(timing.seconds, -half);
        ((at - start) / (timing.seconds + timing.fade)).clamp(0.0, 1.0)
    };
    let other = if before && at < half {
        Some((-1, (half - at) / timing.fade))
    } else if after && at >= timing.seconds - half {
        Some((1, (at - timing.seconds + half) / timing.fade))
    } else {
        None
    };
    let share = other.map_or(0.0, |(_, weight)| weight);
    let own = Layer { offset: 0, progress: progress(0), weight: 1.0 - share };
    let others = other.map(|(offset, weight)| Layer { offset, progress: progress(offset), weight });
    std::iter::once(own).chain(others).collect()
}

/// How bright the frame is `at` seconds into a slide: the first comes out
/// of black and the last goes back into it, over the whole of a slide
/// shorter than the fade.
pub(super) fn brightness(timing: Timing, at: f64, (first, last): (bool, bool)) -> f64 {
    let rising = if first { at / FADE_IN.min(timing.seconds) } else { 1.0 };
    let falling = if last { (timing.seconds - at) / FADE_OUT.min(timing.seconds) } else { 1.0 };
    rising.min(falling).clamp(0.0, 1.0)
}

/// The frame of `size` showing each card as far through as given, mixed
/// by their weights, at `light`.
pub(super) fn frame<'a>(
    layers: &[(&'a Card, f64, f64)],
    size: (u32, u32),
    light: f64,
) -> Cow<'a, [u8]> {
    let mut drawn =
        layers.iter().map(|&(card, progress, share)| (drawn(card, progress, size), share));
    let Some((first, _)) = drawn.next() else { return Cow::Owned(black(size)) };
    let second = drawn.next();
    if second.is_none() && light >= 1.0 {
        return first;
    }
    let other = fixed(second.as_ref().map_or(0.0, |(_, share)| *share) * light);
    let own = fixed(light).saturating_sub(other);
    let second = second.as_ref().map(|(pixels, _)| &pixels[..]);
    Cow::Owned(mixed(&first, second, (own, other)))
}

/// Two frames mixed, or one dimmed, by shares of 256 that add up to 256
/// at most, in whole numbers.
fn mixed(first: &[u8], second: Option<&[u8]>, (own, other): (u16, u16)) -> Vec<u8> {
    let part = |value: u8, share: u16| u16::from(value) * share;
    let back = |sum: u16| u8::try_from((sum + 128) >> 8).unwrap_or(u8::MAX);
    second.map_or_else(
        || first.iter().map(|&a| back(part(a, own))).collect(),
        |second| {
            first.iter().zip(second).map(|(&a, &b)| back(part(a, own) + part(b, other))).collect()
        },
    )
}

/// A share from 0 to 1 as a share of 256.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the share is clamped, so it is between 0 and 256"
)]
const fn fixed(share: f64) -> u16 {
    (share.clamp(0.0, 1.0) * 256.0).round() as u16
}

/// The card at `progress` through its zoom, as a frame of `size`: the
/// part of it shown, scaled by SIMD convolution.
fn drawn(card: &Card, progress: f64, (width, height): (u32, u32)) -> Cow<'_, [u8]> {
    let Some(inward) = card.zoom else { return Cow::Borrowed(&card.pixels) };
    let moved = (ZOOM - 1.0) * progress;
    let zoom = if inward { 1.0 + moved } else { ZOOM - moved };
    let (card_w, card_h) = (f64::from(card.width), f64::from(card.height));
    let (across, down) = (card_w / zoom, card_h / zoom);
    let shown = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear)).crop(
        (card_w - across) / 2.0,
        (card_h - down) / 2.0,
        across,
        down,
    );
    let source = ImageRef::new(card.width, card.height, &card.pixels, PixelType::U8x3);
    let mut frame = Image::new(width, height, PixelType::U8x3);
    let done =
        source.ok().and_then(|source| Resizer::new().resize(&source, &mut frame, &shown).ok());
    Cow::Owned(if done.is_some() { frame.into_vec() } else { black((width, height)) })
}

fn black((width, height): (u32, u32)) -> Vec<u8> {
    vec![0; 3 * to_index(width) * to_index(height)]
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float cast saturates, and the value is a rounded channel"
)]
const fn byte(value: f32) -> u8 {
    value.round() as u8
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float cast saturates, and frame sizes are far inside u32"
)]
const fn pixels(value: f64) -> u32 {
    value as u32
}

fn to_index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
