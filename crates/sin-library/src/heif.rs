//! HEIF and HEIC photos, as phones and some cameras save them.
//!
//! They are decoded in Rust with no C library. zune-heic goes first: it
//! matches libheif pixel for pixel. heic-rs takes what zune-heic refuses,
//! chiefly 10-bit pictures from cameras and some Android phones.
//!
//! Both decoders apply the rotation, mirroring and crop the file stores, so
//! the Exif orientation a HEIC file also carries must not be applied again.
//! The colour profile phones store, Display P3 on iPhones, is turned into
//! sRGB.

use image::{DynamicImage, GrayAlphaImage, GrayImage, RgbImage, RgbaImage};
use zune_heic::HeifDecoder;
use zune_heic::zune_core::bytestream::ZCursor;
use zune_heic::zune_core::colorspace::ColorSpace;
use zune_heic::zune_core::options::DecoderOptions;

use crate::colour;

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
    let major = &bytes[8..12];
    let compatible = bytes[16..end].as_chunks::<4>().0.iter().map(<[u8; 4]>::as_slice);
    std::iter::once(major).chain(compatible).any(|brand| BRANDS.iter().any(|b| b[..] == *brand))
}

/// The picture, turned and cropped as the file says, or `None` when
/// neither decoder can read it.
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

fn fallback(bytes: &[u8]) -> Option<DynamicImage> {
    let image = heic_rs::decode(bytes, &heic_rs::DecodeOptions::default()).ok()?;
    (image.layout == heic_rs::PixelLayout::Rgb8).then_some(())?;
    RgbImage::from_raw(image.width, image.height, image.data).map(DynamicImage::from)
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

    /// A 96 × 64 gradient saved by libheif with the Exif orientation 6
    /// (turn 90° clockwise), which it also stored as a HEIF rotation, as
    /// phones do. It carries a date, a camera model and a place.
    const TURNED: &[u8] = include_bytes!("../tests/fixtures/turned.heic");
    /// A 48 × 32 picture coded at 10 bits, which only the fallback reads.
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
        let image = decode(TURNED).expect("decodes");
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
    fn the_fallback_reads_ordinary_photos_too() {
        assert!(threads() >= 1);
        assert!(fallback(TURNED).is_some_and(|image| image.dimensions() == (64, 96)));
    }
}
