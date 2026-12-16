//! Colour management.
//!
//! Every photo is turned into sRGB as it is decoded, from the profile it
//! carries, so one taken in Display P3 or Adobe RGB shows and exports with
//! its real colours rather than dull ones. A camera set to Adobe RGB often
//! carries no profile and says so in its Exif instead (colour space
//! uncalibrated, interoperability R03), which counts too.
//!
//! Pictures of high dynamic range, by the PQ or HLG transfer, are brought
//! down to an ordinary screen's range as they are turned (see [`hdr`]).
//!
//! A [`Screen`] turns sRGB into a screen's own profile, last, for screens
//! that show more than sRGB.

mod hdr;

use std::io::Cursor;
use std::sync::Arc;

use exif::{In, Tag, Value};
use image::{DynamicImage, ImageBuffer, Pixel, RgbaImage};
use moxcms::{
    CicpColorPrimaries, CicpProfile, ColorProfile, DataColorSpace, Layout, MatrixCoefficients,
    TransferCharacteristics, TransformExecutor, TransformOptions, Xyzd,
};
use rayon::prelude::*;
use sin_cast::SaturatingFrom;

/// Where a photo's colours come from, when it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The ICC profile the file carries.
    Profile(Vec<u8>),
    /// Adobe RGB (1998), as a camera's Exif says without a profile.
    AdobeRgb,
    /// Colour primaries and a transfer function by their H.273 code
    /// points, as AVIF files give them without a profile, and the
    /// brightest light the picture holds in nits, if the file says.
    Cicp {
        /// The code point of the colour primaries.
        primaries: u8,
        /// The code point of the transfer function.
        transfer: u8,
        /// The brightest light in the picture, in nits, if the file says.
        brightest: Option<u32>,
    },
}

/// How far a profile's primaries may be from sRGB's and still count as
/// sRGB, in XYZ.
const NEAR: f64 = 0.003;
/// Rows turned at a time on each core.
const ROWS: usize = 64;

/// Where the colours of a photo in these bytes come from: its profile,
/// else what its Exif says, else nothing, which means sRGB.
pub fn source(bytes: &[u8], profile: Option<Vec<u8>>) -> Option<Source> {
    profile.map(Source::Profile).or_else(|| adobe_in_exif(bytes).then_some(Source::AdobeRgb))
}

/// Whether the Exif in the file says Adobe RGB: colour space uncalibrated
/// and the R03 interoperability rule.
fn adobe_in_exif(bytes: &[u8]) -> bool {
    let Ok(exif) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) else {
        return false;
    };
    let uncalibrated = exif
        .get_field(Tag::ColorSpace, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .is_some_and(|space| space == 0xFFFF);
    let rule = exif.get_field(Tag::InteroperabilityIndex, In::PRIMARY).map(|field| &field.value);
    let r03 = matches!(rule, Some(Value::Ascii(texts)) if texts.iter().any(|t| t == b"R03"));
    uncalibrated && r03
}

/// The picture with its colours turned into sRGB from where they came
/// from. Pictures in sRGB already, in grey, or with a profile that cannot
/// be read stay as they are.
///
/// A picture of high dynamic range is brought down to an ordinary
/// screen's, and comes out at 16 bits a channel.
pub fn into_srgb(picture: DynamicImage, source: Option<&Source>) -> DynamicImage {
    if let Some(&Source::Cicp { primaries, transfer, brightest }) = source
        && let Some(tone) = hdr::Tone::new(primaries, transfer, brightest)
    {
        return tone.apply(picture);
    }
    let Some(profile) = source.and_then(profile) else { return picture };
    if looks_like_srgb(&profile) {
        return picture;
    }
    turned(picture, &profile, &ColorProfile::new_srgb()).unwrap_or_else(|picture| picture)
}

/// The colour profile a source stands for, if it is one of colours.
fn profile(source: &Source) -> Option<ColorProfile> {
    match source {
        Source::Profile(bytes) => ColorProfile::new_from_slice(bytes)
            .ok()
            .filter(|profile| profile.color_space == DataColorSpace::Rgb),
        Source::AdobeRgb => Some(ColorProfile::new_adobe_rgb()),
        Source::Cicp { primaries, transfer, .. } => {
            Some(ColorProfile::new_from_cicp(CicpProfile {
                color_primaries: CicpColorPrimaries::try_from(*primaries).ok()?,
                transfer_characteristics: TransferCharacteristics::try_from(*transfer).ok()?,
                matrix_coefficients: MatrixCoefficients::Bt709,
                full_range: true,
            }))
        }
    }
}

/// Whether a profile's primaries are sRGB's, as most profiles in photos
/// are, so turning its colours would change nothing that shows.
fn looks_like_srgb(profile: &ColorProfile) -> bool {
    let srgb = ColorProfile::new_srgb();
    let near = |a: Xyzd, b: Xyzd| {
        (a.x - b.x).abs() < NEAR && (a.y - b.y).abs() < NEAR && (a.z - b.z).abs() < NEAR
    };
    near(profile.red_colorant, srgb.red_colorant)
        && near(profile.green_colorant, srgb.green_colorant)
        && near(profile.blue_colorant, srgb.blue_colorant)
}

/// The picture turned from one profile to another, or given back as it
/// was when its kind of pixels or the profiles cannot be turned.
fn turned(
    picture: DynamicImage,
    from: &ColorProfile,
    to: &ColorProfile,
) -> Result<DynamicImage, DynamicImage> {
    let options = TransformOptions::default();
    match picture {
        DynamicImage::ImageRgb8(image) => {
            let turn = from.create_transform_8bit(Layout::Rgb, to, Layout::Rgb, options);
            each_row(image, turn.ok().as_deref()).map(DynamicImage::from).map_err(Into::into)
        }
        DynamicImage::ImageRgba8(image) => {
            let turn = from.create_transform_8bit(Layout::Rgba, to, Layout::Rgba, options);
            each_row(image, turn.ok().as_deref()).map(DynamicImage::from).map_err(Into::into)
        }
        DynamicImage::ImageRgb16(image) => {
            let turn = from.create_transform_16bit(Layout::Rgb, to, Layout::Rgb, options);
            each_row(image, turn.ok().as_deref()).map(DynamicImage::from).map_err(Into::into)
        }
        DynamicImage::ImageRgba16(image) => {
            let turn = from.create_transform_16bit(Layout::Rgba, to, Layout::Rgba, options);
            each_row(image, turn.ok().as_deref()).map(DynamicImage::from).map_err(Into::into)
        }
        other => Err(other),
    }
}

type Buffer<P> = ImageBuffer<P, Vec<<P as Pixel>::Subpixel>>;

/// The picture's pixels turned, a band of rows at a time on every core,
/// or the picture as it was if there is no turn or it fails.
fn each_row<P, T>(
    image: Buffer<P>,
    turn: Option<&(dyn TransformExecutor<T> + Send + Sync)>,
) -> Result<Buffer<P>, Buffer<P>>
where
    P: Pixel<Subpixel = T>,
    T: Copy + Default + Send + Sync,
{
    let Some(turn) = turn else { return Err(image) };
    let (width, height) = image.dimensions();
    let band = (usize::saturating_from(width) * usize::from(P::CHANNEL_COUNT) * ROWS).max(1);
    let mut out = vec![T::default(); image.as_raw().len()];
    let done = image
        .as_raw()
        .par_chunks(band)
        .zip(out.par_chunks_mut(band))
        .try_for_each(|(from, to)| turn.transform(from, to));
    match done {
        Ok(()) => ImageBuffer::from_raw(width, height, out).ok_or(image),
        Err(_) => Err(image),
    }
}

/// A screen's colours: what pictures, in sRGB, are turned into before
/// they are shown on it.
#[derive(Clone)]
pub struct Screen {
    turn: Arc<moxcms::Transform8BitExecutor>,
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Screen")
    }
}

impl Screen {
    /// A screen described by an ICC profile, such as the one its maker or
    /// a calibration made for it.
    ///
    /// # Errors
    ///
    /// Fails when the profile cannot be read or turned into a transform.
    pub fn from_profile(bytes: &[u8]) -> Result<Self, String> {
        let profile = ColorProfile::new_from_slice(bytes)
            .map_err(|error| format!("the screen profile cannot be read ({error})"))?;
        if profile.color_space != DataColorSpace::Rgb {
            return Err("the screen profile is not of red, green and blue".to_owned());
        }
        Self::of(&profile)
    }

    /// A wide-gamut screen that shows Display P3, as many laptops and
    /// newer monitors do.
    ///
    /// # Errors
    ///
    /// Fails when the built-in profile cannot be turned into a transform.
    pub fn display_p3() -> Result<Self, String> {
        Self::of(&ColorProfile::new_display_p3())
    }

    fn of(profile: &ColorProfile) -> Result<Self, String> {
        let options = TransformOptions::default();
        let turn = ColorProfile::new_srgb()
            .create_transform_8bit(Layout::Rgba, profile, Layout::Rgba, options)
            .map_err(|error| format!("the screen profile cannot be used ({error})"))?;
        Ok(Self { turn })
    }

    /// The picture as the screen should be given it.
    #[must_use]
    pub fn show(&self, picture: RgbaImage) -> RgbaImage {
        each_row(picture, Some(self.turn.as_ref())).unwrap_or_else(|picture| picture)
    }
}

#[cfg(test)]
mod tests;
