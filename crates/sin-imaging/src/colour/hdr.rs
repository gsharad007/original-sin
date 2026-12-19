//! High-dynamic-range pictures, coded with the PQ or HLG transfer, brought
//! down to what an ordinary screen shows, in the way BT.2390 describes.
//!
//! Each pixel's light is worked out in nits: PQ gives it outright; HLG
//! gives the scene's, which is shown as a display of 1000 nits shows it,
//! with the system gamma of 1.2 that BT.2100 gives such a display. White
//! paper is 203 nits (BT.2408), and an ordinary screen's white stands for
//! it. Light up to a knee somewhat below that white is kept as it is;
//! brighter light, up to the brightest the picture holds (as its file
//! says, else 1000 nits), is eased into what is left by BT.2390's spline,
//! in PQ's own steps, which are even to the eye. The spline is applied to
//! each pixel's brightest channel and the other two are scaled with it, so
//! colours keep their hue instead of turning white. The colours are then
//! turned from the picture's primaries into sRGB's, and any too strong for
//! sRGB are scaled back, not clipped one channel at a time.

use image::{DynamicImage, ImageBuffer, Pixel, Rgb, Rgba};
use moxcms::{CicpColorPrimaries, CicpProfile, ColorProfile, MatrixCoefficients};
use moxcms::{TransferCharacteristics, Xyzd};
use rayon::prelude::*;
use sin_cast::{NearestFrom, SaturatingFrom};

/// The H.273 code points of the two high-dynamic-range transfers.
pub(super) const PQ: u8 = 16;
pub(super) const HLG: u8 = 18;
/// White paper, in nits: what an ordinary screen's white stands for.
pub(super) const WHITE: f32 = 203.0;
/// The brightest an HLG display shows, and what a PQ picture is taken to
/// hold when its file does not say, as most are mastered to.
pub(super) const BRIGHTEST: f32 = 1000.0;
/// HLG's system gamma for a display of 1000 nits, less one.
const HLG_GAMMA: f32 = 0.2;
/// Pixels turned at a time on each core.
const PIXELS: usize = 1 << 14;

/// How one picture is brought down.
pub(super) struct Tone {
    transfer: u8,
    /// Light in nits for each 16-bit sample, as the transfer gives it, of
    /// the scene for HLG.
    light: Vec<f32>,
    /// How much each primary adds to the light, for HLG's display gamma.
    weights: [f32; 3],
    /// From the picture's primaries to sRGB's, both in linear light.
    matrix: [[f32; 3]; 3],
    /// The brightest light in PQ's steps, which the spline's steps count
    /// from.
    peak: f32,
    /// Where the spline starts, and what it ends at, as parts of `peak`.
    knee: f32,
    top: f32,
}

impl Tone {
    /// How a picture with these primaries and this transfer, holding light
    /// up to `brightest` nits, is brought down; `None` when the transfer is
    /// not PQ or HLG or the primaries are not known.
    pub(super) fn new(primaries: u8, transfer: u8, brightest: Option<u32>) -> Option<Self> {
        let decode: fn(f32) -> f32 = match transfer {
            PQ => pq_light,
            HLG => hlg_scene,
            _ => return None,
        };
        // WHY: primaries H.273 defines; moxcms takes reserved ones too
        matches!(primaries, 1 | 4..=12 | 22).then_some(())?;
        let from = colorants(CicpColorPrimaries::try_from(primaries).ok()?);
        let to = colorants(CicpColorPrimaries::Bt709);
        let peak = pq_signal(brightest_shown(transfer, brightest));
        let top = pq_signal(WHITE) / peak;
        Some(Self {
            transfer,
            light: (0..=u16::MAX).map(|sample| decode(f32::from(sample) / 65535.0)).collect(),
            weights: from[1],
            matrix: product(&inverse(&to)?, &from),
            peak,
            knee: 1.5f32.mul_add(top, -0.5),
            top,
        })
    }

    /// The picture brought down, at 16 bits a channel, keeping its alpha.
    pub(super) fn apply(&self, picture: DynamicImage) -> DynamicImage {
        if picture.color().has_alpha() {
            DynamicImage::from(self.each::<Rgba<u16>>(picture.into_rgba16()))
        } else {
            DynamicImage::from(self.each::<Rgb<u16>>(picture.into_rgb16()))
        }
    }

    fn each<P: Pixel<Subpixel = u16>>(
        &self,
        mut image: ImageBuffer<P, Vec<u16>>,
    ) -> ImageBuffer<P, Vec<u16>> {
        let channels = usize::from(P::CHANNEL_COUNT);
        image.par_chunks_mut(PIXELS * channels).for_each(|band| {
            let pixels = band.chunks_exact_mut(channels);
            for (rgb, pixel) in pixels.filter_map(|p| Some((*p.first_chunk::<3>()?, p))) {
                let shown = self.shown(rgb);
                pixel.iter_mut().zip(shown).for_each(|(slot, value)| *slot = srgb_sample(value));
            }
        });
        image
    }

    /// A pixel's colour in sRGB's primaries and linear light, where 1 is
    /// the screen's white.
    pub(super) fn shown(&self, samples: [u16; 3]) -> [f32; 3] {
        let light = |sample: u16| self.light.get(usize::from(sample)).copied().unwrap_or_default();
        let nits = self.nits(samples.map(light));
        let most = nits[0].max(nits[1]).max(nits[2]);
        let scale = if most > 0.0 { self.eased(most) / most / WHITE } else { 0.0 };
        let [r, g, b] = nits.map(|light| light * scale);
        let turned =
            self.matrix.map(|row| row[2].mul_add(b, row[1].mul_add(g, row[0] * r)).max(0.0));
        let over = turned[0].max(turned[1]).max(turned[2]).max(1.0);
        turned.map(|value| value / over)
    }

    /// Light in nits as a display shows it: PQ's as it is, HLG's scene
    /// light lifted by the display's gamma.
    fn nits(&self, light: [f32; 3]) -> [f32; 3] {
        if self.transfer != HLG {
            return light;
        }
        let [r, g, b] = light;
        let scene = self.weights[2].mul_add(b, self.weights[1].mul_add(g, self.weights[0] * r));
        let gain = BRIGHTEST * scene.max(0.0).powf(HLG_GAMMA);
        light.map(|light| light * gain)
    }

    /// Light of `nits` as it is shown, eased by BT.2390's spline above the
    /// knee so the brightest the picture holds comes to white.
    pub(super) fn eased(&self, nits: f32) -> f32 {
        if self.top >= 1.0 {
            return nits.min(WHITE);
        }
        let at = pq_signal(nits) / self.peak;
        if at <= self.knee {
            return nits;
        }
        let t = ((at - self.knee) / (1.0 - self.knee)).min(1.0);
        let (t2, t3) = (t * t, t * t * t);
        let start = 2.0f32.mul_add(t3, -3.0 * t2) + 1.0;
        let slope = 2.0f32.mul_add(-t2, t3) + t;
        let end = (-2.0f32).mul_add(t3, 3.0 * t2);
        let eased = end.mul_add(self.top, start.mul_add(self.knee, slope * (1.0 - self.knee)));
        pq_light(eased * self.peak)
    }
}

/// The brightest light a picture is taken to hold, in nits: an HLG
/// display's, else what the file says, from white paper's up to PQ's
/// most, else what most pictures are mastered to.
fn brightest_shown(transfer: u8, said: Option<u32>) -> f32 {
    let said = said.map_or(BRIGHTEST, |nits| u16::try_from(nits).map_or(10_000.0, f32::from));
    if transfer == HLG { BRIGHTEST } else { said.clamp(WHITE, 10_000.0) }
}

/// PQ's constants (SMPTE ST 2084).
const M1: f32 = 2610.0 / 16384.0;
const M2: f32 = 2523.0 / 4096.0 * 128.0;
const C1: f32 = 3424.0 / 4096.0;
const C2: f32 = 2413.0 / 4096.0 * 32.0;
const C3: f32 = 2392.0 / 4096.0 * 32.0;

/// Light in nits from a PQ signal of 0 to 1.
pub(super) fn pq_light(signal: f32) -> f32 {
    let power = signal.clamp(0.0, 1.0).powf(1.0 / M2);
    10_000.0 * ((power - C1).max(0.0) / C3.mul_add(-power, C2)).powf(1.0 / M1)
}

/// The PQ signal of light in nits.
pub(super) fn pq_signal(nits: f32) -> f32 {
    let power = (nits / 10_000.0).clamp(0.0, 1.0).powf(M1);
    (C2.mul_add(power, C1) / C3.mul_add(power, 1.0)).powf(M2)
}

/// HLG's constants (BT.2100).
const HLG_A: f32 = 0.178_832_77;
const HLG_B: f32 = 0.284_668_92;
const HLG_C: f32 = 0.559_910_7;

/// The scene's light, 0 to 1, from an HLG signal of 0 to 1.
pub(super) fn hlg_scene(signal: f32) -> f32 {
    if signal <= 0.5 {
        signal * signal / 3.0
    } else {
        (((signal - HLG_C) / HLG_A).exp() + HLG_B) / 12.0
    }
}

/// A 16-bit sRGB sample of linear light from 0 to 1.
fn srgb_sample(light: f32) -> u16 {
    let light = light.clamp(0.0, 1.0);
    let coded = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055f32.mul_add(light.powf(1.0 / 2.4), -0.055)
    };
    u16::saturating_from((coded * 65535.0).round())
}

/// The rows of the matrix from linear red, green and blue of these
/// primaries to XYZ (D50, as profiles keep it).
fn colorants(primaries: CicpColorPrimaries) -> [[f32; 3]; 3] {
    let profile = ColorProfile::new_from_cicp(CicpProfile {
        color_primaries: primaries,
        transfer_characteristics: TransferCharacteristics::Linear,
        matrix_coefficients: MatrixCoefficients::Bt709,
        full_range: true,
    });
    let row = |pick: fn(&Xyzd) -> f64| {
        [&profile.red_colorant, &profile.green_colorant, &profile.blue_colorant]
            .map(|colorant| f32::nearest_from(pick(colorant)))
    };
    [row(|xyz| xyz.x), row(|xyz| xyz.y), row(|xyz| xyz.z)]
}

#[expect(clippy::indexing_slicing, reason = "rows, columns and k run over 0..3 on 3 by 3 arrays")]
fn product(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let cell = |row: usize, column: usize| (0..3).map(|k| a[row][k] * b[k][column]).sum();
    [0, 1, 2].map(|row| [0, 1, 2].map(|column| cell(row, column)))
}

#[expect(
    clippy::indexing_slicing,
    reason = "rows and columns are 0, 1 or 2, or taken modulo three, on a 3 by 3 array"
)]
fn inverse(m: &[[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let cofactor = |row: usize, column: usize| {
        let (r1, r2) = ((row + 1) % 3, (row + 2) % 3);
        let (c1, c2) = ((column + 1) % 3, (column + 2) % 3);
        m[r1][c1].mul_add(m[r2][c2], -(m[r1][c2] * m[r2][c1]))
    };
    let determinant: f32 = (0..3).map(|column| m[0][column] * cofactor(0, column)).sum();
    (determinant.abs() > 1e-9)
        .then(|| [0, 1, 2].map(|row| [0, 1, 2].map(|column| cofactor(column, row) / determinant)))
}
