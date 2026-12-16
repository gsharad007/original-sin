//! AVIF photos, decoded in Rust with no C library.
//!
//! The file's items are read here: the primary picture, which may be one
//! AV1 picture or a grid of them, and its alpha if it has one. An animated
//! AVIF shows its first frame, which the file also keeps as its primary
//! picture, or else is read from the start of its track. rav1d, a Rust
//! port of the dav1d decoder, decodes the pictures: Rerun's build of it,
//! which has a safe interface and is built without assembly, so building
//! the app needs no assembler. The picture is turned from YUV here by the
//! file's colour description, cut to its clean aperture, and its rotation
//! and mirroring are applied, so the Exif orientation it may also carry
//! must not be applied again. Turning its colours into sRGB is left to the
//! caller, from the profile or primaries it comes with.
#![forbid(unsafe_code)]

mod boxes;
mod items;
mod sound;
mod track;

use image::{DynamicImage, ImageBuffer, Rgb, Rgba};
use rayon::prelude::*;
use re_rav1d::pixel::YUVRange;
use re_rav1d::{Decoder, Picture, PixelLayout, PlanarImageComponent, Plane, Settings};

use self::boxes::{Properties, long, word};
use self::items::Items;
use sin_cast::{NearestFrom, SaturatingFrom};

/// A decoded AVIF picture, upright, with where its colours come from.
#[derive(Clone, Debug)]
pub struct Avif {
    /// RGB, with alpha if the file has some: 8 bits a channel if it was
    /// coded so, else 16.
    pub picture: DynamicImage,
    /// Where the colours come from, if not sRGB.
    pub colours: Option<Colours>,
    /// The brightest light in the picture in nits, if the file says: what
    /// a high-dynamic-range picture is brought down from.
    pub brightest: Option<u32>,
}

/// Where a picture's colours come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Colours {
    /// The ICC profile the file carries.
    Profile(Vec<u8>),
    /// Colour primaries and a transfer function by their H.273 code points.
    Cicp {
        /// The code point of the colour primaries.
        primaries: u8,
        /// The code point of the transfer function.
        transfer: u8,
    },
}

/// The file-type brands of AV1-coded HEIF files: a still picture or a
/// sequence.
const BRANDS: [&[u8; 4]; 2] = [b"avif", b"avis"];
/// The largest picture decoded, in pixels, and the most all of a grid's
/// tiles may hold: as for HEIC, a small file cannot ask for gigabytes.
const MOST_PIXELS: u32 = 1 << 28;
/// How many times the decoder is asked for its picture before giving up.
const TRIES: usize = 64;

/// Whether the bytes are an AVIF file, by the brands in its `ftyp` box.
/// AVIF files name the HEIF brand `mif1` too, so this is asked before any
/// HEIC decoder is tried.
#[must_use]
pub fn is_avif(bytes: &[u8]) -> bool {
    boxes::brands(bytes).any(|brand| BRANDS.contains(&brand))
}

/// The picture, turned as the file says, or `None` when it cannot be read.
/// An animated AVIF gives its first frame.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Avif> {
    sound::sound(bytes).then_some(())?;
    let still = Items::read(bytes).and_then(|items| still(&items));
    still.or_else(|| first_frame(bytes))
}

/// The file's primary picture. A gain map's tone-mapped picture is made
/// from a base picture and the gain map; the base, which is what readers
/// that know no gain maps show, is shown.
fn still(items: &Items<'_>) -> Option<Avif> {
    let mut id = items.primary;
    if items.kind(id)? == *b"tmap" {
        id = *items.linked(*b"dimg", id).first()?;
    }
    let colour = Tiles::of(items, id)?;
    let alpha = items.linking(*b"auxl", id).find(|&alpha| items.properties(alpha).alpha);
    let premultiplied = alpha.is_some_and(|alpha| items.linked(*b"prem", id).contains(&alpha));
    let alpha = alpha.and_then(|alpha| Tiles::of(items, alpha));
    let mut properties = items.properties(id);
    if let Some(&tile) = items.linked(*b"dimg", id).first() {
        properties = properties.or_colours_of(&items.properties(tile));
    }
    shown(&Decoded::new(colour, alpha, premultiplied, &properties), &properties)
}

/// The first frame of an animated AVIF's track, for a file that keeps no
/// still picture.
fn first_frame(bytes: &[u8]) -> Option<Avif> {
    let (sample, properties) = track::first(bytes)?;
    let colour = Tiles::one(picture(sample)?, None)?;
    shown(&Decoded::new(colour, None, false, &properties), &properties)
}

fn shown(decoded: &Decoded, properties: &Properties) -> Option<Avif> {
    let picture = properties.turned(decoded.image()?);
    Some(Avif { picture, colours: properties.colours(), brightest: properties.brightest })
}

/// The pictures an item is made of: a grid's tiles, row by row, or the one
/// picture.
struct Tiles {
    pictures: Vec<Picture>,
    columns: u32,
    /// The size of the whole, which tiles at the right and bottom may
    /// overhang.
    size: (u32, u32),
}

impl Tiles {
    /// The item's pictures, decoded, if it is an AV1 picture or a grid of
    /// them.
    fn of(items: &Items<'_>, id: u32) -> Option<Self> {
        match &items.kind(id)? {
            b"av01" => {
                let size = items.properties(id).size;
                Self::one(picture(items.data(id)?)?, size)
            }
            b"grid" => Self::grid(items, id),
            _ => None,
        }
    }

    /// One picture, which must be as large as the file said if it did.
    fn one(picture: Picture, said: Option<(u32, u32)>) -> Option<Self> {
        let size = (picture.width(), picture.height());
        (said.is_none_or(|said| said == size) && usual(&picture)).then_some(())?;
        Some(Self { pictures: vec![picture], columns: 1, size })
    }

    /// A grid's tiles: AV1 pictures all of one size, shape and depth, as
    /// many as its rows and columns and covering its size.
    fn grid(items: &Items<'_>, id: u32) -> Option<Self> {
        let (rows, columns, size) = layout(&items.data(id)?)?;
        let tiles = items.linked(*b"dimg", id);
        let whole = tiles.len() == usize::saturating_from(rows) * usize::saturating_from(columns);
        whole.then_some(())?;
        let tile = tile_size(items, tiles)?;
        covers((rows, columns), tile, size).then_some(())?;
        let pictures = tiles.par_iter().map(|&tile| picture(items.data(tile)?));
        let pictures = pictures.collect::<Option<Vec<_>>>()?;
        alike(&pictures, tile).then_some(Self { pictures, columns, size })
    }

    fn tile(&self) -> (u32, u32) {
        self.pictures.first().map_or((0, 0), |picture| (picture.width(), picture.height()))
    }

    fn bits(&self) -> u32 {
        self.pictures.first().map_or(8, |picture| u32::try_from(picture.bit_depth()).unwrap_or(8))
    }
}

/// The size each of a grid's tiles says it has, if they are AV1 pictures
/// all of one size holding no more pixels together than the most decoded.
/// It is asked before they are decoded, from the property each must have.
fn tile_size(items: &Items<'_>, tiles: &[u32]) -> Option<(u32, u32)> {
    let sizes = tiles.iter().map(|&tile| {
        (items.kind(tile)? == *b"av01").then_some(())?;
        items.properties(tile).size
    });
    let sizes = sizes.collect::<Option<Vec<_>>>()?;
    let tile = *sizes.first()?;
    let pixels = u64::from(tile.0) * u64::from(tile.1) * u64::saturating_from(sizes.len());
    (sizes.iter().all(|&each| each == tile) && pixels <= u64::from(MOST_PIXELS)).then_some(tile)
}

/// Whether a decoded picture has a depth read here and some pixels.
fn usual(picture: &Picture) -> bool {
    matches!(picture.bit_depth(), 8 | 10 | 12) && picture.width() > 0 && picture.height() > 0
}

/// A grid's rows, columns and size, from its `ImageGrid` description.
/// Whether tiles of `tile` size, `rows` by `columns`, cover the picture.
fn covers((rows, columns): (u32, u32), tile: (u32, u32), size: (u32, u32)) -> bool {
    u64::from(tile.0) * u64::from(columns) >= u64::from(size.0)
        && u64::from(tile.1) * u64::from(rows) >= u64::from(size.1)
}

/// Whether every tile has the tile size, the first's depth and layout, and
/// a form this reader draws.
fn alike(pictures: &[Picture], tile: (u32, u32)) -> bool {
    let Some(first) = pictures.first() else { return false };
    let like = |picture: &Picture| {
        (picture.width(), picture.height()) == tile
            && picture.bit_depth() == first.bit_depth()
            && picture.pixel_layout() == first.pixel_layout()
    };
    pictures.iter().all(|picture| like(picture) && usual(picture))
}

fn layout(grid: &[u8]) -> Option<(u32, u32, (u32, u32))> {
    (*grid.first()? == 0).then_some(())?;
    let wide = grid.get(1)? & 1 == 1;
    let rows = u32::from(*grid.get(2)?) + 1;
    let columns = u32::from(*grid.get(3)?) + 1;
    let size = grid_size(grid, wide)?;
    let pixels = u64::from(size.0) * u64::from(size.1);
    (pixels > 0 && pixels <= u64::from(MOST_PIXELS)).then_some((rows, columns, size))
}

/// The picture's width and height, in 32 bits when `wide`, else in 16.
fn grid_size(grid: &[u8], wide: bool) -> Option<(u32, u32)> {
    if wide {
        Some((long(grid, 4)?, long(grid, 8)?))
    } else {
        Some((u32::from(word(grid, 4)?), u32::from(word(grid, 6)?)))
    }
}

/// The one picture in `av1`, coded data for a single frame. The decoder
/// is never given nothing, which it refuses with an abort when built with
/// debug assertions.
fn picture(av1: Vec<u8>) -> Option<Picture> {
    (!av1.is_empty()).then_some(())?;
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
            plane
                .get(at..)
                .and_then(|rest| rest.first_chunk::<2>())
                .map_or(0, |&two| u16::from_ne_bytes(two))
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
fn sited(at: usize, shift: usize, count: usize) -> (f32, usize, usize) {
    if shift == 0 {
        return (0.0, at, at);
    }
    let last = count.saturating_sub(1);
    let place = (f32::nearest_from(at) - 0.5) / 2.0;
    if place <= 0.0 {
        return (0.0, 0, 0);
    }
    let first = (at - 1) / 2;
    (place.fract(), first.min(last), (first + 1).min(last))
}

/// What the decoder gave and what the file says about it.
struct Decoded {
    colour: Tiles,
    alpha: Option<Tiles>,
    premultiplied: bool,
    matrix: Matrix,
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
    fn new(colour: Tiles, alpha: Option<Tiles>, premultiplied: bool, said: &Properties) -> Self {
        // WHY: an alpha plane is used only if it is laid out as the colour is
        let alpha = alpha.filter(|alpha| {
            (alpha.columns, alpha.size, alpha.tile(), alpha.pictures.len())
                == (colour.columns, colour.size, colour.tile(), colour.pictures.len())
        });
        let matrix = Matrix::of(said.cicp.map(|cicp| cicp.matrix));
        Self { colour, alpha, premultiplied, matrix }
    }

    /// A reader for each tile.
    fn readers(&self) -> Vec<Reader> {
        let bits = self.colour.bits();
        let alpha_bits = self.alpha.as_ref().map_or(8, Tiles::bits);
        let alphas = self.alpha.as_ref().map(|alpha| &alpha.pictures);
        let tiles = self.colour.pictures.iter().enumerate();
        tiles
            .map(|(at, colour)| Reader {
                luma: Samples::of(colour, PlanarImageComponent::Y),
                chroma: chroma(colour),
                alpha: alphas.and_then(|alphas| alphas.get(at)).map(|alpha| {
                    (Samples::of(alpha, PlanarImageComponent::Y), Levels::of(alpha, alpha_bits))
                }),
                levels: Levels::of(colour, bits),
                matrix: self.matrix,
                premultiplied: self.premultiplied,
            })
            .collect()
    }

    /// The picture in RGB, with alpha if it has some: 8 bits a channel if
    /// it was coded so, else 16.
    fn image(&self) -> Option<DynamicImage> {
        let readers = self.readers();
        let (width, height) = self.colour.tile();
        let (across, down) = (usize::saturating_from(width), usize::saturating_from(height));
        let columns = usize::saturating_from(self.colour.columns);
        let pixels = |x: usize, y: usize| {
            let (column, row) = (x / across, y / down);
            let reader = readers.get(row * columns + column);
            reader.map_or([0.0; 4], |reader| reader.rgba(x - column * across, y - row * down))
        };
        let size = self.colour.size;
        let alpha = self.alpha.is_some();
        match (self.colour.bits() > 8, alpha) {
            (false, false) => rgb::<Rgb<u8>>(size, filled(size, 3, pixels, byte)),
            (false, true) => rgb::<Rgba<u8>>(size, filled(size, 4, pixels, byte)),
            (true, false) => rgb::<Rgb<u16>>(size, filled(size, 3, pixels, wide)),
            (true, true) => rgb::<Rgba<u16>>(size, filled(size, 4, pixels, wide)),
        }
    }
}

/// The colour planes of a picture, and how much smaller they are than it,
/// unless it is grey.
fn chroma(picture: &Picture) -> Option<Chroma> {
    let shifts = match picture.pixel_layout() {
        PixelLayout::I400 => None,
        PixelLayout::I420 => Some((1, 1)),
        PixelLayout::I422 => Some((1, 0)),
        PixelLayout::I444 => Some((0, 0)),
    };
    let plane = |component| Samples::of(picture, component);
    let (width, height) =
        (usize::saturating_from(picture.width()), usize::saturating_from(picture.height()));
    shifts.map(|(across, down)| Chroma {
        u: plane(PlanarImageComponent::U),
        v: plane(PlanarImageComponent::V),
        shifts: (across, down),
        size: ((width + across) >> across, (height + down) >> down),
    })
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

fn byte(value: f32) -> u8 {
    u8::saturating_from((value.clamp(0.0, 1.0) * 255.0).round())
}

fn wide(value: f32) -> u16 {
    u16::saturating_from((value.clamp(0.0, 1.0) * 65535.0).round())
}

#[cfg(test)]
mod tests;
