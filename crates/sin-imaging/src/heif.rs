//! HEIF and HEIC photos, as phones and some cameras save them.
//!
//! They are decoded in Rust with no C library. zune-heic goes first: it
//! matches libheif pixel for pixel. heic-rs takes what zune-heic refuses,
//! chiefly 10-bit pictures from cameras and some Android phones, which it
//! decodes at 16 bits a channel so edits keep every step they were coded
//! with.
//!
//! Both decoders apply the rotation, mirroring and crop the file stores, so
//! the Exif orientation a HEIC file also carries must not be applied again.
//! The colours phones store, a Display P3 profile on iPhones or H.273 code
//! points on others, are turned into sRGB.

use heic_rs::PixelLayout;
use image::{DynamicImage, GrayAlphaImage, GrayImage, ImageBuffer, Rgb, RgbImage, Rgba, RgbaImage};
use zune_heic::HeifDecoder;
use zune_heic::zune_core::bytestream::ZCursor;
use zune_heic::zune_core::colorspace::ColorSpace;
use zune_heic::zune_core::options::DecoderOptions;

use crate::colour;

#[cfg(test)]
mod damaged;
mod small;
pub use small::small;

/// The largest picture decoded, in pixels. A small file cannot ask for
/// gigabytes: past this it is refused.
const MOST_PIXELS: u64 = heic_rs::DEFAULT_MAX_PIXELS;
/// The longest side either way, for panoramas.
const MOST_SIDE: usize = 1 << 16;
/// The most coded picture data read, which a 48-megapixel photo is far below.
const MOST_DATA: usize = 1 << 28;

/// The file-type brands of HEVC-coded HEIF files.
const BRANDS: [&[u8; 4]; 8] =
    [b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1"];

/// Whether the bytes are a HEIF file, by the brands in its `ftyp` box. An
/// AVIF file is one too, but has its own decoder: it is checked first.
pub fn is_heif(bytes: &[u8]) -> bool {
    let Some(size) = bytes.get(..4).and_then(|size| <[u8; 4]>::try_from(size).ok()) else {
        return false;
    };
    let end = usize::try_from(u32::from_be_bytes(size)).unwrap_or(0).min(bytes.len());
    if bytes.get(4..8) != Some(b"ftyp") || end < 16 {
        return false;
    }
    let (Some(major), Some(rest)) = (bytes.get(8..12), bytes.get(16..end)) else { return false };
    let compatible = rest.as_chunks::<4>().0.iter().map(<[u8; 4]>::as_slice);
    std::iter::once(major).chain(compatible).any(|brand| BRANDS.iter().any(|b| b[..] == *brand))
}

/// The picture, turned and cropped as the file says, or `None` when
/// neither decoder can read it.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let bounded = imagesize::blob_size(bytes).is_ok_and(|size| {
        let pixels = u64::try_from(size.width.saturating_mul(size.height)).unwrap_or(u64::MAX);
        pixels <= MOST_PIXELS
    });
    bounded.then(|| exact(bytes)).flatten().or_else(|| fallback(bytes))
}

fn exact(bytes: &[u8]) -> Option<DynamicImage> {
    let options = DecoderOptions::default()
        .set_max_width(MOST_SIDE)
        .set_max_height(MOST_SIDE)
        .set_hevc_max_mdat_size(MOST_DATA)
        .set_num_threads(threads());
    let mut decoder = HeifDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.set_max_pixels(usize::try_from(MOST_PIXELS).unwrap_or(usize::MAX));
    let pixels = decoder.decode().ok()?;
    let width = u32::try_from(decoder.width()?).ok()?;
    let height = u32::try_from(decoder.height()?).ok()?;
    let picture = picture(decoder.colorspace()?, (width, height), pixels)?;
    let profile = decoder.icc_data().cloned().map(colour::Source::Profile);
    Some(colour::into_srgb(picture, profile.as_ref()))
}

/// The decoded pixels as a picture, if they are of a kind it can hold.
fn picture(
    space: ColorSpace,
    (width, height): (u32, u32),
    pixels: Vec<u8>,
) -> Option<DynamicImage> {
    match space {
        ColorSpace::RGB => RgbImage::from_raw(width, height, pixels).map(DynamicImage::from),
        ColorSpace::RGBA => RgbaImage::from_raw(width, height, pixels).map(DynamicImage::from),
        ColorSpace::Luma => GrayImage::from_raw(width, height, pixels).map(DynamicImage::from),
        ColorSpace::LumaA => {
            GrayAlphaImage::from_raw(width, height, pixels).map(DynamicImage::from)
        }
        _ => None,
    }
}

/// What zune-heic refuses: at 16 bits a channel when it was coded deeper
/// than 8, in sRGB.
fn fallback(bytes: &[u8]) -> Option<DynamicImage> {
    let info = heic_rs::probe(bytes).ok()?;
    let layout = match (info.bit_depth > 8, info.has_alpha) {
        (true, false) => PixelLayout::Rgb16,
        (true, true) => PixelLayout::Rgba16,
        (false, false) => PixelLayout::Rgb8,
        (false, true) => PixelLayout::Rgba8,
    };
    let options = heic_rs::DecodeOptions::default().with_layout(layout);
    let picture = pixels(heic_rs::decode(bytes, &options).ok()?)?;
    Some(colour::into_srgb(picture, colours(bytes).as_ref()))
}

/// The decoded pixels as a picture of their depth.
fn pixels(image: heic_rs::Image) -> Option<DynamicImage> {
    let (width, height) = (image.width, image.height);
    let deep = |data: &[u8]| -> Vec<u16> {
        data.as_chunks::<2>().0.iter().map(|&pair| u16::from_ne_bytes(pair)).collect()
    };
    match image.layout {
        PixelLayout::Rgb8 => RgbImage::from_raw(width, height, image.data).map(DynamicImage::from),
        PixelLayout::Rgba8 => {
            RgbaImage::from_raw(width, height, image.data).map(DynamicImage::from)
        }
        PixelLayout::Rgb16 => {
            ImageBuffer::<Rgb<u16>, _>::from_raw(width, height, deep(&image.data))
                .map(DynamicImage::from)
        }
        PixelLayout::Rgba16 => {
            ImageBuffer::<Rgba<u16>, _>::from_raw(width, height, deep(&image.data))
                .map(DynamicImage::from)
        }
        _ => None,
    }
}

/// The colours a HEIF file declares for its picture, on it or on its
/// tiles: a profile, else H.273 code points.
fn colours(bytes: &[u8]) -> Option<colour::Source> {
    let context = heic_rs::context::Context::open(bytes).ok()?;
    let primary = context.meta.primary;
    if let Some(profile) = context.declared_icc(primary).ok().flatten() {
        return Some(colour::Source::Profile(profile.to_vec()));
    }
    let nclx = context.declared_nclx(primary).ok().flatten()?;
    let (primaries, transfer) =
        (u8::try_from(nclx.primaries).ok()?, u8::try_from(nclx.transfer).ok()?);
    // WHY: heic-rs reads no light levels, so PQ is taken as mastered to 1000 nits, as most are
    Some(colour::Source::Cicp { primaries, transfer, brightest: None })
}

/// Every core the machine has, for the tiles of a phone photo.
fn threads() -> u8 {
    std::thread::available_parallelism()
        .map_or(4, |cores| u8::try_from(cores.get()).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use image::GenericImageView;

    use super::*;

    /// A 96 x 64 gradient saved by libheif with the Exif orientation 6
    /// (turn 90 degrees clockwise), which it also stored as a HEIF rotation, as
    /// phones do. It carries a date, a camera model and a place.
    const TURNED: &[u8] = include_bytes!("../tests/fixtures/turned.heic");
    /// A 48 x 32 picture coded at 10 bits, which only the fallback reads.
    const DEEP: &[u8] = include_bytes!("../tests/fixtures/deep.heic");

    #[test]
    fn heif_files_are_known_by_their_brands() {
        assert!(is_heif(TURNED) && is_heif(DEEP));
        let mut avif_only = TURNED[..32].to_vec();
        avif_only[8..12].copy_from_slice(b"avif");
        avif_only[16..32].copy_from_slice(b"avifmiafMA1Bmiaf");
        assert!(!is_heif(&avif_only), "AV1 pictures are not HEVC ones");
        assert!(!is_heif(b"\xFF\xD8\xFF\xE0 a jpeg") && !is_heif(&[]) && !is_heif(&[0; 12]));
        let mut short = TURNED[..24].to_vec();
        short[..4].copy_from_slice(&8_u32.to_be_bytes());
        assert!(!is_heif(&short), "a box too small for a brand");
    }

    #[test]
    fn photos_come_out_turned_once_not_twice() {
        let image = exact(TURNED).expect("the exact decoder reads it, not the fallback");
        assert_eq!(decode(TURNED).as_ref(), Some(&image));
        assert_eq!(image.dimensions(), (64, 96), "the stored rotation is applied once");
        let (left, right) = (image.get_pixel(2, 48), image.get_pixel(61, 48));
        assert!(left[2] > 200 && right[0] > 200, "the red top turned to the right");
    }

    #[test]
    fn ten_bit_photos_fall_back_and_junk_is_refused() {
        assert!(exact(DEEP).is_none(), "the exact decoder refuses 10-bit pictures");
        let image = decode(DEEP).expect("the fallback reads them");
        assert_eq!(image.dimensions(), (48, 32));
        let mut broken = TURNED.to_vec();
        broken.truncate(TURNED.len() / 2);
        assert!(decode(&broken).is_none());
        assert!(decode(b"not a picture").is_none());
    }

    #[test]
    fn ten_bit_photos_keep_their_finer_steps() {
        let image = decode(DEEP).expect("decoded");
        assert_eq!(image.color(), image::ColorType::Rgb16);
        let levels =
            |values: &[u16]| values.iter().collect::<std::collections::BTreeSet<_>>().len();
        let deep = image.to_rgb16().into_raw();
        let cut: Vec<u16> =
            image.to_rgb8().into_raw().into_iter().map(|v| u16::from(v) * 257).collect();
        assert!(
            levels(&deep) > levels(&cut),
            "{} levels, {} at 8 bits",
            levels(&deep),
            levels(&cut)
        );
        let options = heic_rs::DecodeOptions::default().with_layout(PixelLayout::Rgb8);
        let eight = heic_rs::decode(DEEP, &options).expect("8 bits").data;
        let near = deep.iter().zip(&eight).all(|(&d, &e)| d.abs_diff(u16::from(e) * 257) <= 128);
        assert!(near, "within half a step of the same decoder at 8 bits");
    }

    #[test]
    fn pixels_of_each_layout_become_a_picture_of_their_depth() {
        let of = |layout: PixelLayout, data: Vec<u8>| {
            pixels(heic_rs::Image { data, width: 1, height: 1, layout }).map(|p| p.color())
        };
        let white = u16::MAX.to_ne_bytes();
        assert_eq!(of(PixelLayout::Rgb8, vec![1, 2, 3]), Some(image::ColorType::Rgb8));
        assert_eq!(of(PixelLayout::Rgba8, vec![1, 2, 3, 4]), Some(image::ColorType::Rgba8));
        assert_eq!(of(PixelLayout::Rgb16, white.repeat(3)), Some(image::ColorType::Rgb16));
        assert_eq!(of(PixelLayout::Rgba16, white.repeat(4)), Some(image::ColorType::Rgba16));
        assert_eq!(of(PixelLayout::Bgr8, vec![1, 2, 3]), None, "not asked for");
        assert_eq!(of(PixelLayout::Rgb16, vec![0; 5]), None, "short");
    }

    #[test]
    fn the_colours_a_file_declares_are_read() {
        let srgb = Some(colour::Source::Cicp { primaries: 1, transfer: 13, brightest: None });
        assert_eq!(colours(DEEP), srgb, "code points");
        assert_eq!(colours(b"not a picture"), None);
    }

    #[test]
    fn the_fallback_reads_ordinary_photos_too() {
        assert!(threads() >= 1);
        assert!(fallback(TURNED).is_some_and(|image| image.dimensions() == (64, 96)));
    }
}
