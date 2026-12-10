//! AVIF photos, decoded in Rust with no C library.
//!
//! avif-parse finds the AV1 picture in the file, and its alpha if it has
//! one. rav1d, a Rust port of the dav1d decoder, decodes them: Rerun's
//! build of it, which has a safe interface and is built without assembly,
//! so building the app needs no assembler. The picture is turned from YUV
//! here by the file's colour description, and its rotation and mirroring
//! are applied, so the Exif orientation it may also carry must not be
//! applied again. Turning its colours into sRGB is left to the caller,
//! from the profile or primaries it comes with.

mod boxes;
mod sound;

use std::io::Cursor;

use image::{DynamicImage, ImageBuffer, Rgb, Rgba};
use rayon::prelude::*;
use re_rav1d::pixel::YUVRange;
use re_rav1d::{Decoder, Picture, PixelLayout, PlanarImageComponent, Plane, Settings};

use self::boxes::Properties;

/// A decoded AVIF picture, upright, with where its colours come from.
#[derive(Clone, Debug)]
pub struct Avif {
    /// RGB, with alpha if the file has some: 8 bits a channel if it was
    /// coded so, else 16.
    pub picture: DynamicImage,
    /// Where the colours come from, if not sRGB.
    pub colours: Option<Colours>,
}

/// Where a picture's colours come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Colours {
    /// The ICC profile the file carries.
    Profile(Vec<u8>),
    /// Colour primaries and a transfer function by their H.273 code points.
    Cicp { primaries: u8, transfer: u8 },
}

/// The file-type brands of AV1-coded HEIF files: a still picture or a
/// sequence. avif-parse reads no file whose main brand is a sequence's,
/// but no other decoder here reads one either.
const BRANDS: [&[u8; 4]; 2] = [b"avif", b"avis"];
/// The largest picture decoded, in pixels: as for HEIC, a small file
/// cannot ask for gigabytes.
const MOST_PIXELS: u32 = 1 << 28;
/// How many times the decoder is asked for its picture before giving up.
const TRIES: usize = 64;

/// Whether the bytes are an AVIF file, by the brands in its `ftyp` box.
/// AVIF files name the HEIF brand `mif1` too, so this is asked before any
/// HEIC decoder is tried.
pub fn is_avif(bytes: &[u8]) -> bool {
    boxes::brands(bytes).any(|brand| BRANDS.contains(&brand))
}

/// The picture, turned as the file says, or `None` when it cannot be read.
pub fn decode(bytes: &[u8]) -> Option<Avif> {
    sound::sound(bytes).then_some(())?;
    let file = avif_parse::read_avif(&mut Cursor::new(bytes)).ok()?;
    let size = file.primary_item_metadata().ok()?;
    let pixels = size.max_frame_width.get().checked_mul(size.max_frame_height.get())?;
    let bits = u32::from(size.bit_depth);
    (pixels <= MOST_PIXELS && matches!(bits, 8 | 10 | 12)).then_some(())?;
    let properties = Properties::of(bytes);
    let premultiplied = file.premultiplied_alpha;
    let colour = picture(file.primary_item.to_vec())?;
    let alpha = file.alpha_item.and_then(|alpha| picture(alpha.to_vec()));
    let matrix = Matrix::of(properties.cicp.map(|cicp| cicp.matrix));
    let decoded = Decoded { colour, alpha, premultiplied, matrix, bits };
    let picture = properties.turned(decoded.image()?);
    Some(Avif { picture, colours: properties.colours() })
}

/// The one picture in `av1`, coded data for a single frame.
fn picture(av1: Vec<u8>) -> Option<Picture> {
    let mut settings = Settings::new();
    settings.set_frame_size_limit(MOST_PIXELS);
    settings.set_max_frame_delay(1);
    let mut decoder = Decoder::with_settings(&settings).ok()?;
    let mut sent = decoder.send_data(av1, None, None, None);
    for _ in 0..TRIES {
        match decoder.get_picture() {
            Ok(picture) => return Some(picture),
            Err(error) if error.is_again() => {}
            Err(_) => return None,
        }
        sent = match sent {
            Err(error) if error.is_again() => decoder.send_pending_data(),
            Err(_) => return None,
            Ok(()) => Ok(()),
        };
    }
    None
}

/// How YUV turns into RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Matrix {
    /// The planes are green, blue and red.
    Identity,
    /// Luma and two colour differences, by the weights of red and blue.
    Ycbcr { red: f32, blue: f32 },
}

impl Matrix {
    /// The matrix for an H.273 code; BT.601's when it is missing or not
    /// one of the usual ones, as libavif does.
    const fn of(code: Option<u16>) -> Self {
        let (red, blue) = match code {
            Some(0) => return Self::Identity,
            Some(1) => (0.2126, 0.0722),
            Some(4) => (0.30, 0.11),
            Some(7) => (0.212, 0.087),
            Some(9 | 10) => (0.2627, 0.0593),
            _ => (0.299, 0.114),
        };
        Self::Ycbcr { red, blue }
    }

    /// Red, green and blue from 0 to 1, from samples as they were coded.
    fn rgb(self, levels: Levels, [luma, cb, cr]: [f32; 3]) -> [f32; 3] {
        match self {
            Self::Identity => [levels.luma(cr), levels.luma(luma), levels.luma(cb)],
            Self::Ycbcr { red, blue } => {
                let (light, cb, cr) = (levels.luma(luma), levels.chroma(cb), levels.chroma(cr));
                let r = 2.0f32.mul_add((1.0 - red) * cr, light);
                let b = 2.0f32.mul_add((1.0 - blue) * cb, light);
                let g = blue.mul_add(-b, red.mul_add(-r, light)) / (1.0 - red - blue);
                [r, g, b]
            }
        }
    }
}

/// The coded range of a plane's samples.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Levels {
    /// How many bits each sample has: 8, 10 or 12.
    bits: u32,
    /// Whether the samples use every level, not only video's.
    full: bool,
}

impl Levels {
    fn of(picture: &Picture, bits: u32) -> Self {
        Self { bits, full: picture.color_range() == YUVRange::Full }
    }

    fn scale(self) -> f32 {
        f32::from(1u16 << (self.bits - 8))
    }

    fn top(self) -> f32 {
        f32::from(u16::MAX >> (16 - self.bits))
    }

    /// Luma, or a plane read like it, from 0 to 1.
    fn luma(self, sample: f32) -> f32 {
        if self.full {
            sample / self.top()
        } else {
            16.0f32.mul_add(-self.scale(), sample) / (219.0 * self.scale())
        }
    }

    /// A colour difference, from -0.5 to 0.5.
    fn chroma(self, sample: f32) -> f32 {
        let middle = 128.0 * self.scale();
        if self.full {
            (sample - middle) / self.top()
        } else {
            (sample - middle) / (224.0 * self.scale())
        }
    }
}

/// One plane of a picture and how to find a sample in it.
struct Samples {
    plane: Plane,
    stride: usize,
    wide: bool,
}

impl Samples {
    fn of(picture: &Picture, component: PlanarImageComponent) -> Self {
        let stride = usize::try_from(picture.stride(component)).unwrap_or(0);
        Self { plane: picture.plane(component), stride, wide: picture.bit_depth() > 8 }
    }

    /// The sample at `x` across and `y` down, or nought outside the plane.
    fn at(&self, x: usize, y: usize) -> f32 {
        let plane: &[u8] = &self.plane;
        let sample = if self.wide {
            let at = y * self.stride + 2 * x;
            plane.get(at..at + 2).map_or(0, |two| u16::from_ne_bytes([two[0], two[1]]))
        } else {
            plane.get(y * self.stride + x).map_or(0, |&one| u16::from(one))
        };
        f32::from(sample)
    }
}

/// The two colour planes, which may be half as wide, or half as wide and
/// high, as the luma plane.
struct Chroma {
    u: Samples,
    v: Samples,
    /// Halved across, and halved down, as shifts.
    shifts: (usize, usize),
    /// The colour planes' size.
    size: (usize, usize),
}

impl Chroma {
    /// The colour samples where luma pixel `x`, `y` is, blended from the
    /// four nearest, each sited midway between the luma pixels it covers.
    fn at(&self, x: usize, y: usize) -> (f32, f32) {
        let (across, x0, x1) = sited(x, self.shifts.0, self.size.0);
        let (down, y0, y1) = sited(y, self.shifts.1, self.size.1);
        let blend = |plane: &Samples| {
            let top = (plane.at(x1, y0) - plane.at(x0, y0)).mul_add(across, plane.at(x0, y0));
            let bottom = (plane.at(x1, y1) - plane.at(x0, y1)).mul_add(across, plane.at(x0, y1));
            (bottom - top).mul_add(down, top)
        };
        (blend(&self.u), blend(&self.v))
    }
}

/// Where luma position `at` falls among colour samples `shift` times
/// halved and `count` long: how far past the first of the two it lies
/// between, and the two.
#[expect(clippy::cast_precision_loss, reason = "a picture is far narrower than 2^24")]
fn sited(at: usize, shift: usize, count: usize) -> (f32, usize, usize) {
    if shift == 0 {
        return (0.0, at, at);
    }
    let last = count.saturating_sub(1);
    let place = (at as f32 - 0.5) / 2.0;
    if place <= 0.0 {
        return (0.0, 0, 0);
    }
    let first = (at - 1) / 2;
    (place.fract(), first.min(last), (first + 1).min(last))
}

/// What the decoder gave and what the file says about it.
struct Decoded {
    colour: Picture,
    alpha: Option<Picture>,
    premultiplied: bool,
    matrix: Matrix,
    bits: u32,
}

/// Reads the colour of each pixel of a decoded picture.
struct Reader {
    luma: Samples,
    chroma: Option<Chroma>,
    alpha: Option<(Samples, Levels)>,
    levels: Levels,
    matrix: Matrix,
    premultiplied: bool,
}

impl Reader {
    /// Red, green, blue and alpha from 0 to 1 at `x` across and `y` down.
    fn rgba(&self, x: usize, y: usize) -> [f32; 4] {
        let luma = self.luma.at(x, y);
        let [red, green, blue] = self.chroma.as_ref().map_or_else(
            || [self.levels.luma(luma); 3],
            |chroma| {
                let (cb, cr) = chroma.at(x, y);
                self.matrix.rgb(self.levels, [luma, cb, cr])
            },
        );
        let opacity =
            self.alpha.as_ref().map_or(1.0, |(alpha, levels)| levels.luma(alpha.at(x, y)));
        let opacity = opacity.clamp(0.0, 1.0);
        let unmultiply = if self.premultiplied && opacity > 0.0 { opacity } else { 1.0 };
        [red / unmultiply, green / unmultiply, blue / unmultiply, opacity]
    }
}

impl Decoded {
    fn reader(&self) -> Reader {
        Reader {
            luma: Samples::of(&self.colour, PlanarImageComponent::Y),
            chroma: self.chroma(),
            alpha: self.alpha(),
            levels: Levels::of(&self.colour, self.bits),
            matrix: self.matrix,
            premultiplied: self.premultiplied,
        }
    }

    /// The colour planes, and how much smaller they are than the picture,
    /// unless it is grey.
    fn chroma(&self) -> Option<Chroma> {
        let shifts = match self.colour.pixel_layout() {
            PixelLayout::I400 => None,
            PixelLayout::I420 => Some((1, 1)),
            PixelLayout::I422 => Some((1, 0)),
            PixelLayout::I444 => Some((0, 0)),
        };
        let plane = |component| Samples::of(&self.colour, component);
        let (width, height) = (self.colour.width() as usize, self.colour.height() as usize);
        shifts.map(|(across, down)| Chroma {
            u: plane(PlanarImageComponent::U),
            v: plane(PlanarImageComponent::V),
            shifts: (across, down),
            size: ((width + across) >> across, (height + down) >> down),
        })
    }

    /// The alpha plane, if there is one the size of the picture.
    fn alpha(&self) -> Option<(Samples, Levels)> {
        let size = |picture: &Picture| (picture.width(), picture.height());
        let alpha = self.alpha.as_ref().filter(|alpha| size(alpha) == size(&self.colour))?;
        Some((Samples::of(alpha, PlanarImageComponent::Y), Levels::of(alpha, self.bits)))
    }

    /// The picture in RGB, with alpha if it has some: 8 bits a channel if
    /// it was coded so, else 16.
    fn image(&self) -> Option<DynamicImage> {
        let reader = self.reader();
        let size = (self.colour.width(), self.colour.height());
        let alpha = reader.alpha.is_some();
        let pixels = |x, y| reader.rgba(x, y);
        let image = match (self.bits > 8, alpha) {
            (false, false) => rgb::<Rgb<u8>>(size, filled(size, 3, pixels, byte)),
            (false, true) => rgb::<Rgba<u8>>(size, filled(size, 4, pixels, byte)),
            (true, false) => rgb::<Rgb<u16>>(size, filled(size, 3, pixels, wide)),
            (true, true) => rgb::<Rgba<u16>>(size, filled(size, 4, pixels, wide)),
        };
        image.filter(|_| size.0 > 0 && size.1 > 0)
    }
}

/// Every pixel's channels, a row at a time on every core.
fn filled<T: Copy + Default + Send>(
    (width, height): (u32, u32),
    channels: usize,
    pixels: impl Fn(usize, usize) -> [f32; 4] + Sync,
    scale: fn(f32) -> T,
) -> Vec<T> {
    let (width, height) =
        (usize::try_from(width).unwrap_or(0), usize::try_from(height).unwrap_or(0));
    let mut out = vec![T::default(); width * height * channels];
    out.par_chunks_mut((width * channels).max(1)).enumerate().for_each(|(y, row)| {
        for (x, pixel) in row.chunks_exact_mut(channels).enumerate() {
            for (slot, value) in pixel.iter_mut().zip(pixels(x, y)) {
                *slot = scale(value);
            }
        }
    });
    out
}

fn rgb<P>((width, height): (u32, u32), samples: Vec<P::Subpixel>) -> Option<DynamicImage>
where
    P: image::Pixel,
    DynamicImage: From<ImageBuffer<P, Vec<P::Subpixel>>>,
{
    ImageBuffer::<P, _>::from_raw(width, height, samples).map(DynamicImage::from)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=65535 first"
)]
fn wide(value: f32) -> u16 {
    (value.clamp(0.0, 1.0) * 65535.0).round() as u16
}

#[cfg(test)]
mod tests;
