//! What coded brightness and colour differences stand for.

use re_rav1d::Picture;
use re_rav1d::pixel::YUVRange;

/// How YUV turns into RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Matrix {
    /// The planes are green, blue and red.
    Identity,
    /// Luma and two colour differences, by the weights of red and blue.
    Ycbcr { red: f32, blue: f32 },
}

impl Matrix {
    /// The matrix for an H.273 code; BT.601's when it is missing or not
    /// one of the usual ones, as libavif does.
    pub(super) const fn of(code: Option<u16>) -> Self {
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

    /// Turns a row of samples as they were coded into red, green and blue
    /// from 0 to 1.
    pub(super) fn line(self, levels: Levels, [luma, cb, cr]: [&mut [f32]; 3]) {
        for ((luma, cb), cr) in luma.iter_mut().zip(cb).zip(cr) {
            [*luma, *cb, *cr] = self.rgb(levels, [*luma, *cb, *cr]);
        }
    }

    /// Red, green and blue from 0 to 1, from samples as they were coded.
    #[inline]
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
pub(super) struct Levels {
    /// How many bits each sample has: 8, 10 or 12.
    bits: u32,
    /// Whether the samples use every level, not only video's.
    full: bool,
}

impl Levels {
    pub(super) fn of(picture: &Picture, bits: u32) -> Self {
        Self { bits, full: picture.color_range() == YUVRange::Full }
    }

    pub(super) fn scale(self) -> f32 {
        f32::from(1u16 << (self.bits - 8))
    }

    pub(super) fn top(self) -> f32 {
        f32::from(u16::MAX >> (16 - self.bits))
    }

    /// A row of luma, or of a plane read like it, from 0 to 1.
    pub(super) fn lights(self, line: &mut [f32]) {
        for light in line {
            *light = self.luma(*light);
        }
    }

    /// Luma, or a plane read like it, from 0 to 1.
    pub(super) fn luma(self, sample: f32) -> f32 {
        if self.full {
            sample / self.top()
        } else {
            16.0f32.mul_add(-self.scale(), sample) / (219.0 * self.scale())
        }
    }

    /// A colour difference, from -0.5 to 0.5.
    pub(super) fn chroma(self, sample: f32) -> f32 {
        let middle = 128.0 * self.scale();
        if self.full {
            (sample - middle) / self.top()
        } else {
            (sample - middle) / (224.0 * self.scale())
        }
    }
}
