//! Making pictures smaller, quickly.
//!
//! Resizing runs SIMD convolution through `fast_image_resize`, many times
//! faster than the `image` crate's filters at the same quality. JPEGs far
//! larger than needed are decoded at a half, a quarter or an eighth of
//! their size, which skips most of the work: here where they are of the
//! usual kind, else by `jpeg-decoder`.

use fast_image_resize::images::{CroppedImage, Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::imageops;
use image::metadata::Orientation;
use image::{DynamicImage, GrayImage, RgbImage, RgbaImage};
use jpeg_decoder::{Decoder, PixelFormat};

use crate::develop::Part;
use crate::small::levels::only_levels;
use crate::{colour, small};

fn options() -> ResizeOptions {
    ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom))
}

/// `image` resized to exactly `width` by `height`.
#[must_use]
pub fn resized(image: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    let (width, height) = (width.max(1), height.max(1));
    let mut out = DynamicImage::new(width, height, image.color());
    match Resizer::new().resize(image, &mut out, &options()) {
        Ok(()) => out,
        Err(_) => image.resize_exact(width, height, imageops::FilterType::CatmullRom),
    }
}

/// Pixels with transparency resized to exactly `width` by `height`.
#[must_use]
pub fn resized_rgba(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    resized_part(image, Part::all(image.dimensions()), (width, height))
}

/// As [`resized_rgba`], only part of the picture, as if there were no more
/// of it.
#[must_use]
pub fn resized_part(image: &RgbaImage, part: Part, size: (u32, u32)) -> RgbaImage {
    let size = (size.0.max(1), size.1.max(1));
    quickly(image, part, size).unwrap_or_else(|| {
        let (left, top) = part.corner;
        let part = imageops::crop_imm(image, left, top, part.size.0, part.size.1);
        imageops::resize(&*part, size.0, size.1, imageops::FilterType::CatmullRom)
    })
}

fn quickly(image: &RgbaImage, part: Part, (width, height): (u32, u32)) -> Option<RgbaImage> {
    let ((left, top), (across, down)) = (part.corner, part.size);
    let whole =
        ImageRef::new(image.width(), image.height(), image.as_raw(), PixelType::U8x4).ok()?;
    let part = CroppedImage::new(&whole, left, top, across, down).ok()?;
    let mut out = Image::new(width, height, PixelType::U8x4);
    Resizer::new().resize(&part, &mut out, &options()).ok()?;
    RgbaImage::from_raw(width, height, out.into_vec())
}

/// The size of `width` by `height` scaled to fit in a square of `side`,
/// keeping its shape and never enlarged.
#[must_use]
pub fn fit(width: u32, height: u32, side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= side {
        return (width, height);
    }
    let scaled = |length: u32| {
        let exact = u64::from(length) * u64::from(side);
        let rounded = (exact + u64::from(longest) / 2) / u64::from(longest);
        u32::try_from(rounded).unwrap_or(side).max(1)
    };
    (scaled(width), scaled(height))
}

/// The most pixels a byte of a JPEG stands for: past what a picture of one
/// colour comes to.
const MOST_IN_A_BYTE: usize = 1024;

/// Whether a JPEG of so many bytes could be as large as it says.
fn holds(bytes: &[u8], (width, height): (u16, u16)) -> bool {
    usize::from(width) * usize::from(height) / MOST_IN_A_BYTE <= bytes.len()
}

/// `image` scaled down to fit in a square of `side`; never enlarged.
#[must_use]
pub fn fitted(image: &DynamicImage, side: u32) -> Option<DynamicImage> {
    let (width, height) = fit(image.width(), image.height(), side);
    (width, height).ne(&(image.width(), image.height())).then(|| resized(image, width, height))
}

/// A JPEG decoded small, turned upright.
///
/// It comes out at the smallest of its whole, half, quarter or eighth
/// sizes that is still at least `side` across. `None` when the file is not
/// a plain JPEG at least twice that size, which the usual decoder handles.
pub fn jpeg_at(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut decoder = Decoder::new(bytes);
    decoder.read_info().ok()?;
    let whole = decoder.info().filter(|whole| holds(bytes, (whole.width, whole.height)))?;
    if u32::from(whole.width.max(whole.height)) < side.saturating_mul(2) {
        return None;
    }
    let image = jpeg_pixels(&mut decoder, (bytes, side))?;
    let profile = colour::source(bytes, decoder.icc_profile());
    let mut image = colour::into_srgb(image, profile.as_ref());
    if let Some(orientation) = decoder.exif_data().and_then(Orientation::from_exif_chunk) {
        image.apply_orientation(orientation);
    }
    Some(image)
}

/// A JPEG decoded at the smallest of its whole, half, quarter or eighth
/// sizes still at least `side` across, as it is stored, not turned
/// upright, with its colour profile.
#[must_use]
pub fn jpeg_unturned(bytes: &[u8], side: u32) -> Option<(DynamicImage, Option<Vec<u8>>)> {
    let mut decoder = Decoder::new(bytes);
    decoder.read_info().ok()?;
    decoder.info().filter(|whole| holds(bytes, (whole.width, whole.height)))?;
    let image = jpeg_pixels(&mut decoder, (bytes, side))?;
    Some((image, decoder.icc_profile()))
}

/// The pixels of a JPEG no smaller than `side`, in its own colours.
fn jpeg_pixels(decoder: &mut Decoder<&[u8]>, (bytes, side): (&[u8], u32)) -> Option<DynamicImage> {
    let whole = decoder.info().map_or(0, |whole| whole.width.max(whole.height));
    let is_eighth_enough = u32::from(whole) / 8 >= side;
    small::decoded(bytes, side)
        .and_then(small::Small::picture)
        .or_else(|| is_eighth_enough.then(|| coarse_pixels(bytes, side)).flatten())
        .or_else(|| usual_pixels(decoder, side))
}

/// An eighth of a JPEG coded coarse to fine.
fn coarse_pixels(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    usual_pixels(&mut Decoder::new(&*only_levels(bytes)?), side)
}

fn usual_pixels(decoder: &mut Decoder<&[u8]>, side: u32) -> Option<DynamicImage> {
    let request = u16::try_from(side).unwrap_or(u16::MAX);
    let scaled = decoder.scale(request, request).ok()?;
    pixels_of(decoder, scaled)
}

/// The decoded pixels, when they are grey or colour, eight bits a channel.
fn pixels_of(decoder: &mut Decoder<&[u8]>, (width, height): (u16, u16)) -> Option<DynamicImage> {
    let pixels = decoder.decode().ok()?;
    let (width, height) = (u32::from(width), u32::from(height));
    match decoder.info()?.pixel_format {
        PixelFormat::RGB24 => {
            Some(DynamicImage::ImageRgb8(RgbImage::from_raw(width, height, pixels)?))
        }
        PixelFormat::L8 => {
            Some(DynamicImage::ImageLuma8(GrayImage::from_raw(width, height, pixels)?))
        }
        PixelFormat::L16 | PixelFormat::CMYK32 => None,
    }
}

#[cfg(test)]
mod tests {
    use image::{ColorType, GenericImageView, Luma, Rgb, Rgba, RgbaImage};

    use super::*;
    use crate::picture::encode_jpeg;

    fn stripes(width: u32, height: u32) -> DynamicImage {
        let shade = |x: u32| if (x / 8).is_multiple_of(2) { 30 } else { 220 };
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            Rgb([shade(x), shade(y), 128])
        }))
    }

    #[test]
    fn fitting_keeps_the_shape_and_never_enlarges() {
        assert_eq!(fit(4000, 3000, 256), (256, 192));
        assert_eq!(fit(3000, 4000, 256), (192, 256));
        assert_eq!(fit(100, 50, 256), (100, 50));
        assert_eq!(fit(10_000, 1, 100), (100, 1), "never thinner than a pixel");
        assert!(fitted(&stripes(40, 20), 100).is_none(), "small enough already");
        let shrunk = fitted(&stripes(400, 200), 100).expect("shrunk");
        assert_eq!((shrunk.dimensions(), shrunk.color()), ((100, 50), ColorType::Rgb8));
    }

    #[test]
    fn only_a_part_past_the_edge_is_left_to_the_slower_way() {
        let image = stripes(40, 20).into_rgba8();
        let part = |corner| Part { corner, size: (30, 15) };
        let quick = quickly(&image, part((10, 5)), (15, 8)).expect("quick");
        assert_eq!(quick, resized_part(&image, part((10, 5)), (15, 8)));
        assert!(quickly(&image, part((11, 5)), (15, 8)).is_none());
        assert_eq!(resized_part(&image, part((11, 5)), (15, 8)).dimensions(), (15, 8));
    }

    #[test]
    fn resizing_keeps_colour_and_transparency() {
        let red = RgbaImage::from_pixel(64, 64, Rgba([200, 10, 10, 255]));
        let small = resized(&DynamicImage::ImageRgba8(red), 16, 8).to_rgba8();
        assert_eq!(small.dimensions(), (16, 8));
        assert!(small.pixels().all(|p| p.0 == [200, 10, 10, 255]));
        let clear = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        let out = resized(&DynamicImage::ImageRgba8(clear), 5, 5).to_rgba8();
        assert!(out.pixels().all(|p| p.0[3] == 0));
        let grey = DynamicImage::ImageLuma16(image::ImageBuffer::from_pixel(8, 8, Luma([900u16])));
        assert_eq!(resized(&grey, 4, 0).dimensions(), (4, 1));
        let half = RgbaImage::from_pixel(8, 8, Rgba([10, 200, 10, 128]));
        let small = resized_rgba(&half, 2, 3);
        assert_eq!(small.dimensions(), (2, 3));
        let near = |a: u8, b: u8| a.abs_diff(b) <= 2;
        assert!(
            small.pixels().all(|p| p.0.iter().zip([10, 200, 10, 128]).all(|(&a, b)| near(a, b))),
            "within rounding of the colour, half seen through: {:?}",
            small.get_pixel(0, 0)
        );
        assert_eq!(resized_rgba(&RgbaImage::new(0, 0), 2, 2).dimensions(), (2, 2), "falls back");
    }

    #[test]
    fn big_jpegs_are_decoded_at_a_fraction_of_their_size() {
        let bytes = encode_jpeg(&stripes(1600, 1200), 90);
        let quarter = jpeg_at(&bytes, 400).expect("decoded small");
        assert_eq!(quarter.dimensions(), (400, 300));
        let eighth = jpeg_at(&bytes, 150).expect("decoded smaller");
        assert_eq!(eighth.dimensions(), (200, 150));
        assert!(jpeg_at(&bytes, 900).is_none(), "not worth it near full size");
        assert!(jpeg_at(b"not a jpeg", 10).is_none());
        assert!(jpeg_at(&[0xFF, 0xD8, 0, 0], 10).is_none(), "broken");
    }

    /// A JPEG with an Exif block saying the camera was held on its side.
    fn turned(jpeg: &[u8]) -> Vec<u8> {
        let tiff = [
            b"II*\0".as_slice(),
            &8u32.to_le_bytes(),
            &1u16.to_le_bytes(),
            &0x0112u16.to_le_bytes(),
            &3u16.to_le_bytes(),
            &1u32.to_le_bytes(),
            &6u32.to_le_bytes(),
            &0u32.to_le_bytes(),
        ]
        .concat();
        let length = u16::try_from(2 + 6 + tiff.len()).expect("small");
        let app1 = [&[0xFF, 0xE1], length.to_be_bytes().as_slice(), b"Exif\0\0", &tiff].concat();
        [&jpeg[..2], &app1, &jpeg[2..]].concat()
    }

    #[test]
    fn a_jpeg_too_short_for_its_size_is_left_but_one_colour_is_not() {
        let plain = encode_jpeg(&RgbImage::from_pixel(1600, 1600, Rgb([255; 3])).into(), 90);
        assert!(jpeg_at(&plain, 200).is_some() && jpeg_unturned(&plain, 200).is_some());
        assert!(holds(&[0; 100], (1024, 100)) && !holds(&[0; 100], (1024, 101)));
        let frame = plain.windows(2).position(|pair| pair == [0xFF, 0xC0]).expect("a frame");
        let huge = [&plain[..frame + 5], &[0xFF; 4], &plain[frame + 9..]].concat();
        assert!(jpeg_at(&huge, 200).is_none() && jpeg_unturned(&huge, 200).is_none());
    }

    #[test]
    fn grey_and_turned_jpegs_come_out_right() {
        let mut grey = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut grey, 90);
        GrayImage::from_pixel(64, 48, Luma([77])).write_with_encoder(encoder).expect("grey");
        let small = jpeg_at(&grey, 8).expect("grey");
        assert_eq!((small.dimensions(), small.color()), ((8, 6), ColorType::L8));
        let upright = jpeg_at(&turned(&encode_jpeg(&stripes(160, 80), 90)), 20).expect("turned");
        assert_eq!(upright.dimensions(), (10, 20), "stood up as the camera was held");
    }
}
