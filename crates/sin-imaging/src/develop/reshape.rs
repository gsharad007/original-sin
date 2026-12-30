//! Straightening, the crop and the lens corrections: which pixels of the
//! camera picture make each tile.
//!
//! A picture only cropped is read pixel for pixel. One turned or bent is
//! read between pixels, from the sixteen round each point, along the
//! Catmull-Rom curves that pass through them (Keys, 1981): sharper than
//! blending the nearest four, which blurs a photo straightened by half a
//! degree. Where each pixel is read from is worked out at the corners of
//! small squares and evened out between them, since the corrections bend
//! the picture far too slowly for a square to show it.

use sin_cast::{SaturatingFrom, pixel_count};
use sin_catalog::develop::{Develop, Mapping, Reading};

use super::camera::Camera;
use super::tile::{Part, Tile};
use crate::channels::between;

mod source;
use source::Source;

/// The longest side of the squares at whose corners places are worked out.
const SQUARE: u32 = 16;

/// The side of the squares for a picture of `whole` pixels. A smaller
/// picture bends more from one pixel to the next, so its squares are
/// smaller, and no place is off by more than a few hundredths of a pixel.
fn square(whole: (u32, u32)) -> u32 {
    (whole.0.max(whole.1) / 16).isqrt().clamp(1, SQUARE)
}

/// How a camera picture of one size becomes the picture drawn.
pub(super) struct Shape {
    /// The size drawn.
    pub(super) size: (u32, u32),
    turned: Option<Turned>,
    /// The corner of a picture that is only cropped.
    corner: (u32, u32),
}

/// A picture turned or bent.
struct Turned {
    mapping: Mapping,
    lens: Lens,
    camera: (f64, f64),
}

/// What the lens's faults change: the light only, or where red and blue are
/// as well.
enum Lens {
    Faultless,
    Dim(Reading),
    Fringed(Reading),
}

impl Lens {
    fn new(recipe: &Develop, camera: (f64, f64)) -> Self {
        let optics = &recipe.optics;
        match (optics.reads_apart(), optics.moves_colours()) {
            (false, _) => Self::Faultless,
            (true, false) => Self::Dim(optics.reading(camera)),
            (true, true) => Self::Fringed(optics.reading(camera)),
        }
    }
}

impl Shape {
    /// The picture that `recipe` makes of a camera picture of `camera`
    /// pixels, a copy of one of `whole` pixels, no longer than `side`.
    pub(super) fn new(
        recipe: &Develop,
        (camera, whole): ((u32, u32), (u32, u32)),
        side: Option<u32>,
    ) -> Self {
        let longest = side.unwrap_or(u32::MAX);
        if let Some((corner, size)) = recipe.cropped(camera) {
            return Self { size: (size.0.min(longest), size.1.min(longest)), turned: None, corner };
        }
        let camera = (f64::from(camera.0), f64::from(camera.1));
        let whole = recipe.shape(f64::from(whole.0), f64::from(whole.1));
        let fitted = crate::scale::fit(pixel_count(whole.0), pixel_count(whole.1), longest);
        let mapping = recipe.mapping(camera.0, camera.1);
        let turned = Turned { mapping, lens: Lens::new(recipe, camera), camera };
        Self { size: fitted, turned: Some(turned), corner: (0, 0) }
    }

    /// The pixels of one part of the picture drawn.
    pub(super) fn tile(&self, camera: &Camera<'_>, part: Part) -> Tile {
        let place = (part, self.size);
        if let Some(turned) = &self.turned {
            return turned.drawn(camera, place);
        }
        let left = i64::from(self.corner.0) + i64::from(part.corner.0);
        Tile::filled(place, camera.is_clear(), |y, row| {
            camera.read((left, i64::from(self.corner.1) + i64::from(y)), row);
        })
    }
}

/// A corner between pixels as shares of a picture of `whole` pixels.
fn shares(corner: (u32, u32), whole: (u32, u32)) -> (f64, f64) {
    let share = |at: u32, of: u32| f64::from(at) / f64::from(of);
    (share(corner.0, whole.0), share(corner.1, whole.1))
}

impl Turned {
    /// The pixels of one part of a picture of so many.
    fn drawn(&self, camera: &Camera<'_>, place: (Part, (u32, u32))) -> Tile {
        let on = (camera, place);
        match &self.lens {
            Lens::Faultless => self.read(on, (Into::into, Source::at)),
            Lens::Dim(lens) => self.read(on, (|at| lit(at, lens), Source::lit)),
            Lens::Fringed(lens) => self.read(on, (|at| self.apart(at, lens), Source::apart)),
        }
    }

    /// The pixels, each `read` by what `at` says of where on the camera
    /// picture it is.
    fn read<const N: usize>(
        &self,
        (camera, (part, whole)): (&Camera<'_>, (Part, (u32, u32))),
        (at, read): (impl Fn((f64, f64)) -> [f64; N], impl Fn(&Source, [f64; N]) -> [f32; 4]),
    ) -> Tile {
        let under = |corner| at(self.mapping.source(shares(corner, whole)));
        Places::new((part, square(whole)), under).filled((camera, whole), read)
    }

    /// Where green, red and blue are read for one point of the camera
    /// picture, across then down, and what their light is multiplied by.
    fn apart(&self, (x, y): (f64, f64), reading: &Reading) -> [f64; 7] {
        let (across, down) = (self.camera.0 / 2.0, self.camera.1 / 2.0);
        // WHY: just the point itself where the lens leaves a colour in its place, which is then read once
        let away = |more: f64| [(x - across).mul_add(more, x), (y - down).mul_add(more, y)];
        let lens = reading.lens((x, y));
        let ([red_x, red_y], [blue_x, blue_y]) = (away(lens.red - 1.0), away(lens.blue - 1.0));
        [x, y, red_x, red_y, blue_x, blue_y, lens.light]
    }
}

/// A point of the camera picture, and what its light is multiplied by.
fn lit((x, y): (f64, f64), reading: &Reading) -> [f64; 3] {
    [x, y, reading.lens((x, y)).light]
}

/// What is read for each pixel of a part, known at the corners of squares.
struct Places<const N: usize> {
    part: Part,
    /// The side of a square.
    square: u32,
    corners: Vec<[f64; N]>,
    /// How many corners lie on each row of them.
    across: usize,
}

impl<const N: usize> Places<N> {
    fn new((part, square): (Part, u32), at: impl Fn((u32, u32)) -> [f64; N]) -> Self {
        let lines = |from: u32, size: u32| {
            (from / square..=(from + size).div_ceil(square)).map(move |line| line * square)
        };
        let columns: Vec<u32> = lines(part.corner.0, part.size.0).collect();
        let rows = lines(part.corner.1, part.size.1);
        let corners = rows.flat_map(|row| columns.iter().map(move |&column| (column, row)));
        Self { part, square, corners: corners.map(at).collect(), across: columns.len() }
    }

    /// The part's pixels, each `read` where it lies.
    fn filled(
        &self,
        (camera, whole): (&Camera<'_>, (u32, u32)),
        read: impl Fn(&Source, [f64; N]) -> [f32; 4],
    ) -> Tile {
        let source = Source::new(camera, &self.corners);
        let mut places = Vec::new();
        Tile::filled((self.part, whole), camera.is_clear(), |y, row| {
            self.along(y, &mut places);
            for (pixel, place) in row.iter_mut().zip(&places) {
                *pixel = read(&source, *place);
            }
        })
    }

    /// The places of one row of pixels, in `out`.
    fn along(&self, y: u32, out: &mut Vec<[f64; N]>) {
        let square = self.square;
        let share = |at: u32| (f64::from(at % square) + 0.5) / f64::from(square);
        let above = usize::saturating_from(y / square - self.part.corner.1 / square) * self.across;
        let line = |start: usize| self.corners.get(start..start + self.across).unwrap_or_default();
        let (upper, lower) = (line(above), line(above + self.across));
        let level: Vec<[f64; N]> =
            upper.iter().zip(lower).map(|(&up, &down)| between(up, down, share(y))).collect();
        let squares = level.iter().zip(level.iter().skip(1));
        let all = squares
            .flat_map(|(&from, &to)| (0..square).map(move |at| between(from, to, share(at))));
        out.clear();
        out.extend(all.skip(usize::saturating_from(self.part.corner.0 % square)));
    }
}

#[cfg(test)]
mod tests;
