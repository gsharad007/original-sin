//! Developing sensor light into a picture: each pixel's missing colours
//! filled in, the camera's colours turned into sRGB under the light the
//! camera saw, and a tone curve like a camera's own.

use image::{ImageBuffer, Rgb};
use rayon::prelude::*;

use super::sensor::{Layout, Sensor, filter};
use sin_cast::{NearestFrom, SaturatingFrom};

/// sRGB's primaries in XYZ, for daylight (D65).
const XYZ_FROM_SRGB: [[f64; 3]; 3] = [
    [0.412_456_4, 0.357_576_1, 0.180_437_5],
    [0.212_672_9, 0.715_152_2, 0.072_175_0],
    [0.019_333_9, 0.119_192_0, 0.950_304_1],
];
/// Steps in the table from linear light to a 16-bit level: one for each
/// level, so the shadows keep every step the sensor saw.
pub(super) const STEPS: usize = 1 << 16;

/// A developed picture, 16 bits a channel.
pub(super) type Picture = ImageBuffer<Rgb<u16>, Vec<u16>>;

/// What turns the camera's colours into sRGB: the camera's white balance,
/// the matrix from its balanced colours to linear sRGB, and the tone
/// curve from linear light to 16-bit levels, as a table of [`STEPS`].
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Colour {
    /// Multipliers that make the light the camera saw neutral, the
    /// smallest one.
    pub balance: [f32; 3],
    pub to_srgb: [[f32; 3]; 3],
    pub tone: Vec<u16>,
}

impl Colour {
    /// From the camera's matrix (XYZ to camera colours) and the camera
    /// colours of something neutral as the photo was taken.
    pub(super) fn new(
        camera_from_xyz: [[f64; 3]; 3],
        neutral: [f64; 3],
        exposure: f64,
    ) -> Option<Self> {
        let camera_from_srgb = multiply(camera_from_xyz, XYZ_FROM_SRGB);
        // WHY: each row scaled to add to one, so sRGB white is the camera's white
        let rows = camera_from_srgb.map(|row| {
            let sum: f64 = row.iter().sum();
            (sum.abs() > f64::EPSILON).then(|| row.map(|v| v / sum))
        });
        let [Some(a), Some(b), Some(c)] = rows else { return None };
        let to_srgb = invert([a, b, c])?;
        if neutral.iter().any(|&v| v <= 0.0 || !v.is_finite()) {
            return None;
        }
        let balance = neutral.map(|v| 1.0 / v);
        let least = balance.iter().copied().fold(f64::INFINITY, f64::min);
        Some(Self {
            balance: balance.map(|v| f32::nearest_from(v / least)),
            to_srgb: to_srgb.map(|row| row.map(f32::nearest_from)),
            tone: tone_table(f32::nearest_from(exposure.clamp(-4.0, 4.0))),
        })
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "from_fn and the range give i, j and k below three, over 3 by 3 arrays"
)]
fn multiply(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// The inverse of a 3 by 3 matrix, if it has one.
#[expect(
    clippy::indexing_slicing,
    reason = "minors take rows and columns from 0 to 2 and from_fn gives i and j below three, \
              over 3 by 3 arrays"
)]
pub(super) fn invert(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let minor = |r0: usize, r1: usize, c0: usize, c1: usize| {
        m[r0][c0].mul_add(m[r1][c1], -(m[r0][c1] * m[r1][c0]))
    };
    let cofactors = [
        [minor(1, 2, 1, 2), -minor(1, 2, 0, 2), minor(1, 2, 0, 1)],
        [-minor(0, 2, 1, 2), minor(0, 2, 0, 2), -minor(0, 2, 0, 1)],
        [minor(0, 1, 1, 2), -minor(0, 1, 0, 2), minor(0, 1, 0, 1)],
    ];
    let determinant: f64 = (0..3).map(|j| m[0][j] * cofactors[0][j]).sum();
    (determinant.abs() > 1e-12)
        .then(|| std::array::from_fn(|i| std::array::from_fn(|j| cofactors[j][i] / determinant)))
}

/// A picture in camera colours, three to a pixel, balanced and clipped.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Planes {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<f32>,
}

/// The sensor's light balanced, clipped where the sensor was full, and
/// with every pixel's three colours: half the size, from each 2 by 2
/// block, when `half`, else by Malvar, He and Cutler's interpolation.
pub(super) fn demosaic(sensor: Sensor, balance: [f32; 3], half: bool) -> Planes {
    let Sensor { width, height, layout, mut light } = sensor;
    match layout {
        Layout::Linear => {
            light.par_chunks_exact_mut(3).for_each(|pixel| balance_in_place(pixel, balance));
            Planes { width, height, rgb: light }
        }
        Layout::Bayer(pattern) => {
            light.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
                for (x, v) in row.iter_mut().enumerate() {
                    let by = balance.get(usize::from(filter(pattern, x, y))).copied();
                    *v = (*v * by.unwrap_or(1.0)).min(1.0);
                }
            });
            let mosaic = Mosaic { width, height, pattern, light: &light };
            if half { mosaic.binned() } else { mosaic.interpolated() }
        }
    }
}

fn balance_in_place(pixel: &mut [f32], balance: [f32; 3]) {
    for (v, by) in pixel.iter_mut().zip(balance) {
        *v = (*v * by).min(1.0);
    }
}

/// Balanced sensor light, one colour per pixel.
struct Mosaic<'a> {
    width: usize,
    height: usize,
    pattern: [[u8; 2]; 2],
    light: &'a [f32],
}

impl Mosaic<'_> {
    fn colour(&self, x: usize, y: usize) -> usize {
        usize::from(filter(self.pattern, x, y))
    }

    /// The light at a place, mirrored back in at the edges, which keeps
    /// the filter's pattern.
    fn at(&self, x: isize, y: isize) -> f32 {
        let mirror = |v: isize, size: usize| {
            let last = size.cast_signed() - 1;
            let v = if v < 0 {
                -v
            } else if v > last {
                2 * last - v
            } else {
                v
            };
            v.clamp(0, last).cast_unsigned()
        };
        let at = mirror(y, self.height) * self.width + mirror(x, self.width);
        self.light.get(at).copied().unwrap_or_default()
    }

    /// Each 2 by 2 block as one pixel: its colours averaged.
    fn binned(&self) -> Planes {
        let (width, height) = (self.width / 2, self.height / 2);
        let rgb = (0..height * width)
            .into_par_iter()
            .flat_map_iter(|at| {
                let (bx, by) = (at % width * 2, at / width * 2);
                let block = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| (bx + dx, by + dy));
                let read = |(x, y): (usize, usize)| {
                    let light = self.light.get(y * self.width + x).copied().unwrap_or_default();
                    (self.colour(x, y), light)
                };
                let totals = block.into_iter().map(read).fold([(0.0_f32, 0.0_f32); 3], added);
                totals.map(|(sum, count)| sum / count.max(1.0))
            })
            .collect();
        Planes { width, height, rgb }
    }

    /// Every pixel's missing colours, each from the neighbours of that
    /// colour corrected by how the pixel's own colour changes there.
    fn interpolated(&self) -> Planes {
        let rgb = (0..self.height)
            .into_par_iter()
            .flat_map_iter(|y| (0..self.width).flat_map(move |x| self.pixel(x, y)))
            .collect();
        Planes { width: self.width, height: self.height, rgb }
    }

    fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let own = self.colour(x, y);
        let (sx, sy) = (x.cast_signed(), y.cast_signed());
        let near = |dx: isize, dy: isize| self.at(sx + dx, sy + dy);
        let mut out = [0.0_f32; 3];
        let mut put = |colour: usize, value: f32| {
            out.get_mut(colour).into_iter().for_each(|slot| *slot = value);
        };
        put(own, near(0, 0));
        if own == 1 {
            put(self.colour(x + 1, y), along(&near, false));
            put(self.colour(x, y + 1), along(&near, true));
        } else {
            put(1, green(&near));
            put(self.colour(x + 1, y + 1), across(&near));
        }
        out.map(|v| v.clamp(0.0, 1.0))
    }
}

/// `totals` of light and count for each colour, with one more reading.
fn added(mut totals: [(f32, f32); 3], (colour, light): (usize, f32)) -> [(f32, f32); 3] {
    if let Some((sum, count)) = totals.get_mut(colour) {
        (*sum, *count) = (*sum + light, *count + 1.0);
    }
    totals
}

/// Green at a red or blue pixel.
fn green(near: &impl Fn(isize, isize) -> f32) -> f32 {
    let sides = near(0, -1) + near(0, 1) + near(-1, 0) + near(1, 0);
    let far = near(0, -2) + near(0, 2) + near(-2, 0) + near(2, 0);
    near(0, 0).mul_add(4.0, sides.mul_add(2.0, -far)) / 8.0
}

/// At a green pixel, the colour beside it in its row, or above and below.
fn along(near: &impl Fn(isize, isize) -> f32, upright: bool) -> f32 {
    let near = |dx: isize, dy: isize| if upright { near(dy, dx) } else { near(dx, dy) };
    let beside = near(-1, 0) + near(1, 0);
    let corners = near(-1, -1) + near(1, -1) + near(-1, 1) + near(1, 1);
    let ends = near(-2, 0) + near(2, 0);
    let tops = near(0, -2) + near(0, 2);
    tops.mul_add(0.5, near(0, 0).mul_add(5.0, beside.mul_add(4.0, -corners - ends))) / 8.0
}

/// At a red pixel, blue, or at a blue one, red: from the corners.
fn across(near: &impl Fn(isize, isize) -> f32) -> f32 {
    let corners = near(-1, -1) + near(1, -1) + near(-1, 1) + near(1, 1);
    let far = near(0, -2) + near(0, 2) + near(-2, 0) + near(2, 0);
    near(0, 0).mul_add(6.0, corners.mul_add(2.0, -1.5 * far)) / 8.0
}

/// The picture in sRGB: camera colours turned by the matrix and through
/// the tone curve to 16-bit levels.
pub(super) fn rendered(planes: &Planes, colour: &Colour) -> Option<Picture> {
    let table = &colour.tone;
    let width = u32::try_from(planes.width).ok()?;
    let height = u32::try_from(planes.height).ok()?;
    let levels: Vec<u16> = planes
        .rgb
        .as_chunks::<3>()
        .0
        .par_iter()
        .flat_map_iter(|&[red, green, blue]| {
            colour.to_srgb.map(|row| {
                let linear = row[0].mul_add(red, row[1].mul_add(green, row[2] * blue));
                table.get(step(linear)).copied().unwrap_or(u16::MAX)
            })
        })
        .collect();
    Picture::from_raw(width, height, levels)
}

fn step(linear: f32) -> usize {
    usize::saturating_from((linear.clamp(0.0, 1.0) * f32::nearest_from(STEPS - 1)).round())
}

/// Linear light to 16-bit levels: brightened, through the sRGB curve, then
/// a gentle S for a camera's contrast.
fn tone_table(exposure: f32) -> Vec<u16> {
    let gain = exposure.exp2();
    (0..STEPS)
        .map(|index| {
            let linear = (f32::nearest_from(index) / f32::nearest_from(STEPS - 1) * gain).min(1.0);
            let encoded = if linear <= 0.003_130_8 {
                linear * 12.92
            } else {
                1.055f32.mul_add(linear.powf(1.0 / 2.4), -0.055)
            };
            let curved = encoded * encoded * 2.0f32.mul_add(-encoded, 3.0);
            let level = 0.3f32.mul_add(curved - encoded, encoded);
            u16::saturating_from((level * 65_535.0).round().clamp(0.0, 65_535.0))
        })
        .collect()
}

#[cfg(test)]
mod tests;
