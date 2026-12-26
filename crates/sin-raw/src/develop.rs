//! Developing sensor light into a picture: each pixel's missing colours
//! filled in, the camera's colours turned into sRGB under the light the
//! camera saw, and a tone curve like a camera's own.

use image::{ImageBuffer, Rgb};
use rayon::prelude::*;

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

mod mosaic;
pub(super) use mosaic::{Planes, demosaic};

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
    reason = "3 by 3 arrays: minors and from_fn only use rows and columns 0 to 2"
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
