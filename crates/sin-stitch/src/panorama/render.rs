//! Drawing the panorama at full size: each photo read again, drawn onto
//! the panorama's cylinder with its light evened out, and blended with
//! the others at every scale (Burt and Adelson, 1983), each part of the
//! panorama taken from the photo it lies nearest the middle of.

use rayon::prelude::*;

use super::crop::{Area, Laid, bounds};
use super::exposure::table;
use super::fit::{Point, Similarity};
use crate::pyramid::{Blend, Plane, depth};
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_imaging::channels::{between as mixed, paired};
use sin_output::made::Deep;

/// The scales the photos are blended at: enough to blend broad light
/// gently, few enough that what lies far from a seam is left alone.
const BANDS: usize = 6;

/// How the panorama is drawn.
pub(super) struct Plan {
    /// Each photo, small, and where it lies.
    pub(super) laid: Vec<Laid>,
    pub(super) gains: Vec<[f64; 3]>,
    pub(super) area: Area,
    /// Pixels of the panorama to each of the area's.
    pub(super) scale: f64,
    pub(super) size: (u32, u32),
}

/// A photo's part of the panorama: its corner and size, in the panorama's
/// pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Patch {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// The panorama so far.
pub(super) struct Drawing<'a> {
    plan: &'a Plan,
    blend: Blend,
    patches: Vec<Option<Patch>>,
    inverse: Vec<Similarity>,
}

impl<'a> Drawing<'a> {
    pub(super) fn new(plan: &'a Plan) -> Self {
        let (width, height) = plan.size;
        let blend = Blend::new(width, height, depth(width, height).min(BANDS));
        let unit = 1 << (blend.scales() - 1);
        let patches = plan.laid.iter().map(|&laid| patch(plan, laid, unit)).collect();
        let inverse = plan.laid.iter().map(|laid| laid.place.inverse()).collect();
        Self { plan, blend, patches, inverse }
    }

    /// Draws photo `photo` in, read at full size as `picture`.
    pub(super) fn add(&mut self, photo: usize, picture: &Deep) {
        let Some(&Some(patch)) = self.patches.get(photo) else { return };
        let Some(gains) = self.plan.gains.get(photo) else { return };
        let tables = gains.map(table);
        let mut planes = [0; 4].map(|_| Plane::zero(patch.width, patch.height));
        let row = usize::try_from(patch.width).unwrap_or(1).max(1);
        let [red, green, blue, weight] = &mut planes;
        let rows = (red.values.par_chunks_mut(row))
            .zip(green.values.par_chunks_mut(row))
            .zip(blue.values.par_chunks_mut(row))
            .zip(weight.values.par_chunks_mut(row));
        rows.enumerate().for_each(|(down, (((red, green), blue), weight))| {
            let y = patch.y + u32::try_from(down).unwrap_or(0);
            let cells = red.iter_mut().zip(green.iter_mut()).zip(blue.iter_mut()).zip(weight);
            for (x, (((red, green), blue), weight)) in (patch.x..patch.x + patch.width).zip(cells) {
                [*red, *green, *blue, *weight] = self.pixel(photo, picture, &tables, (x, y));
            }
        });
        let [red, green, blue, weight] = planes;
        self.blend.add([red, green, blue], weight, (patch.x, patch.y));
    }

    /// The photo's colour at the panorama's pixel, and its weight there:
    /// one if the photo is the one the pixel is taken from.
    fn pixel(
        &self,
        photo: usize,
        picture: &Deep,
        tables: &[Vec<u16>; 3],
        pixel: (u32, u32),
    ) -> [f32; 4] {
        let point = self.point(pixel);
        let ([red, green, blue], inside) = self.sample(photo, picture, tables, point);
        let chosen = inside && self.nearest(point, pixel) == Some(photo);
        [red, green, blue, if chosen { 1.0 } else { 0.0 }]
    }

    pub(super) fn finish(self) -> Deep {
        self.blend.finish()
    }

    /// The panorama's point at the middle of its pixel `(x, y)`.
    fn point(&self, (x, y): (u32, u32)) -> Point {
        let Plan { area, scale, .. } = self.plan;
        (
            (f64::from(x) + 0.5) / scale - 0.5 + area.left,
            (f64::from(y) + 0.5) / scale - 0.5 + area.top,
        )
    }

    /// The photo's colour at the point, its light evened out, from 0 to
    /// 1, and whether the photo holds the point; beyond its edge, its edge's
    /// colour.
    fn sample(
        &self,
        photo: usize,
        picture: &Deep,
        tables: &[Vec<u16>; 3],
        point: Point,
    ) -> ([f32; 3], bool) {
        let (Some(&laid), Some(inverse)) = (self.plan.laid.get(photo), self.inverse.get(photo))
        else {
            return ([0.0; 3], false);
        };
        let small = laid.lens.back(inverse.apply(point));
        let ratio = (
            f64::from(picture.width()) / laid.lens.size().0,
            f64::from(picture.height()) / laid.lens.size().1,
        );
        let full = ((small.0 + 0.5).mul_add(ratio.0, -0.5), (small.1 + 0.5).mul_add(ratio.1, -0.5));
        (between(picture, tables, full), laid.lens.holds(small))
    }

    /// The photo that holds the point nearest its middle, among those
    /// whose patch holds the pixel.
    fn nearest(&self, point: Point, (x, y): (u32, u32)) -> Option<usize> {
        let near = |photo: usize| {
            let laid = self.plan.laid.get(photo)?;
            let (u, v) = self.inverse.get(photo)?.apply(point);
            let (across, down) = laid.lens.reach();
            let inside = laid.lens.holds(laid.lens.back((u, v)));
            inside.then(|| (u.abs() / across).max(v.abs() / down))
        };
        let holding = self.patches.iter().enumerate().filter(|(_, patch)| {
            patch.is_some_and(|p| {
                (p.x..p.x + p.width).contains(&x) && (p.y..p.y + p.height).contains(&y)
            })
        });
        holding
            .filter_map(|(photo, _)| near(photo).map(|nearness| (photo, nearness)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(photo, _)| photo)
    }
}

/// The photo's part of the panorama, with room around it for the blend,
/// its corner on a pixel of every scale; none if it falls outside.
fn patch(plan: &Plan, laid: Laid, unit: u32) -> Option<Patch> {
    let (left, top, right, bottom) = bounds(laid);
    let to = |at: f64, start: f64| (at - start + 0.5).mul_add(plan.scale, -0.5);
    let room = f64::from(2 * unit);
    let (width, height) = (f64::from(plan.size.0), f64::from(plan.size.1));
    let x = (to(left, plan.area.left) - room).floor().clamp(0.0, width);
    let y = (to(top, plan.area.top) - room).floor().clamp(0.0, height);
    let right = (to(right, plan.area.left) + room).ceil().clamp(0.0, width);
    let bottom = (to(bottom, plan.area.top) + room).ceil().clamp(0.0, height);
    let (x, y) = (pixels(x) / unit * unit, pixels(y) / unit * unit);
    let (right, bottom) = (pixels(right), pixels(bottom));
    (right > x && bottom > y).then_some(Patch { x, y, width: right - x, height: bottom - y })
}

/// The picture's colour between its pixels, its light evened out, from 0
/// to 1; beyond its edge, its edge's.
fn between(picture: &Deep, tables: &[Vec<u16>; 3], (x, y): Point) -> [f32; 3] {
    let (width, height) = (f64::from(picture.width() - 1), f64::from(picture.height() - 1));
    let (x, y) = (x.clamp(0.0, width), y.clamp(0.0, height));
    let (left, top) = (x.floor(), y.floor());
    let (right, below) = (x - left, y - top);
    let at = |dx: f64, dy: f64| {
        let pixel =
            picture.get_pixel(pixels((left + dx).min(width)), pixels((top + dy).min(height))).0;
        let [red, green, blue] = [pixel[0], pixel[1], pixel[2]];
        paired(tables.each_ref(), [red, green, blue], |table, value| {
            f64::from(table.get(usize::from(value)).copied().unwrap_or(value))
        })
    };
    let upper = mixed(at(0.0, 0.0), at(1.0, 0.0), right);
    let lower = mixed(at(0.0, 1.0), at(1.0, 1.0), right);
    mixed(upper, lower, below).map(|light| narrow(light / 65535.0))
}

fn pixels(value: f64) -> u32 {
    u32::saturating_from(value.max(0.0))
}

fn narrow(value: f64) -> f32 {
    f32::nearest_from(value)
}
