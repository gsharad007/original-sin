use sin_cast::{NearestFrom, SaturatingFrom};

use super::curve::Line;
use super::hues::Neutral;
use super::{Develop, Finish};

/// Counts per level of red, green and blue, for the automatic fixes.
pub type Levels = [[u32; 256]; 3];

/// The darkest and lightest levels a channel is stretched from, when an
/// automatic fix is on.
type Ends = Option<(u8, u8)>;

/// The darkest and lightest levels, ignoring the outer half percent.
pub(super) fn ends(counts: &[u32; 256]) -> (u8, u8) {
    let total: u64 = counts.iter().map(|&c| u64::from(c)).sum();
    let clip = total / 200;
    let edge = |levels: &[usize]| {
        let mut seen = 0_u64;
        levels.iter().copied().find(|&l| {
            seen += u64::from(counts.get(l).copied().unwrap_or_default());
            seen > clip
        })
    };
    let upward: Vec<usize> = (0..256).collect();
    let downward: Vec<usize> = (0..256).rev().collect();
    let low = edge(&upward).unwrap_or(0);
    let high = edge(&downward).unwrap_or(255);
    let low = u8::try_from(low).unwrap_or(0);
    let high = u8::try_from(high).unwrap_or(u8::MAX);
    if high > low { (low, high) } else { (0, 255) }
}

fn combined([red, green, blue]: &Levels) -> [u32; 256] {
    let mut all = *red;
    for ((all, green), blue) in all.iter_mut().zip(green).zip(blue) {
        *all += green + blue;
    }
    all
}

pub(super) fn stretch(value: f64, (low, high): (u8, u8)) -> f64 {
    let (low, high) = (f64::from(low) / 255.0, f64::from(high) / 255.0);
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

impl Develop {
    /// One lookup table per channel for every tone adjustment. `levels` are
    /// the picture's own counts, needed only by the automatic fixes.
    #[must_use]
    pub fn tables(&self, levels: &Levels) -> [[u8; 256]; 3] {
        self.level_tables(levels)
            .map(|table| table.map(|level| level_byte(f64::from(level) / 255.0)))
    }

    /// As [`Self::tables`], with each entry a level from 0 to 255 that
    /// keeps its fraction, for reading between entries.
    #[must_use]
    pub fn level_tables(&self, levels: &Levels) -> [[f32; 256]; 3] {
        let toning = Toning::new(self);
        self.channels(&toning, levels).map(|(gain, ends)| {
            std::array::from_fn(|level| {
                f32::nearest_from(toning.at(level_fraction(level), gain, ends) * 255.0)
            })
        })
    }

    /// As [`Self::tables`], for pictures of 16 bits a channel: 65,536
    /// entries a channel, so no two levels that differ are made one.
    #[must_use]
    pub fn deep_tables(&self, levels: &Levels) -> [Vec<u16>; 3] {
        let toning = Toning::new(self);
        let channels = self.channels(&toning, levels);
        let table = |(gain, ends): (f64, Ends)| -> Vec<u16> {
            let at = |level| toning.at(deep_fraction(level), gain, ends);
            (0..=u16::MAX).map(|level| deep_level(at(level))).collect()
        };
        let [first, second, third] = channels;
        if first.1 == second.1 && second.1 == third.1 && self.neutral.is_none() {
            let one = table(first);
            [one.clone(), one.clone(), one]
        } else {
            channels.map(table)
        }
    }

    /// The darkest and lightest levels each channel is stretched from by
    /// the automatic fixes, if either is on.
    fn ends(&self, levels: &Levels) -> [Ends; 3] {
        let all = ends(&combined(levels));
        levels.each_ref().map(|counts| {
            let own = if self.auto_colour { ends(counts) } else { all };
            (self.auto_contrast || self.auto_colour).then_some(own)
        })
    }

    /// Each channel's white balance and the ends it is stretched from.
    fn channels(&self, toning: &Toning<'_>, levels: &Levels) -> [(f64, Ends); 3] {
        let ([red, green, blue], [low, middle, high]) = (toning.gains, self.ends(levels));
        [(red, low), (green, middle), (blue, high)]
    }

    /// The colour step that follows the tables: saturation, warmth and the
    /// finish.
    #[must_use]
    pub fn grade(&self) -> Grade {
        Grade {
            saturation: 1.0 + f32::from(self.saturation) / 100.0,
            warmth: f32::from(self.warmth) * 0.3,
            finish: self.finish,
        }
    }
}

/// The tone adjustments, made ready to be worked out at many levels.
struct Toning<'a> {
    develop: &'a Develop,
    /// Each channel's white balance.
    gains: [f64; 3],
    /// The exposure as a factor.
    gain: f64,
    /// The contrast as a slope through the middle.
    slope: f64,
    line: Line,
}

impl<'a> Toning<'a> {
    fn new(develop: &'a Develop) -> Self {
        Self {
            develop,
            gains: develop.neutral.map_or([1.0; 3], Neutral::gains),
            gain: (f64::from(develop.exposure) / 66.0).exp2(),
            slope: 1.0 + f64::from(develop.contrast) / 100.0,
            line: develop.curve.line(),
        }
    }

    /// The level that `value` of a channel becomes, both from 0 to 1,
    /// balanced by the channel's `balance` first, then stretched from
    /// `auto` when an automatic fix is on.
    fn at(&self, value: f64, balance: f64, auto: Ends) -> f64 {
        let develop = self.develop;
        let value = (value * balance).min(1.0);
        let value = auto.map_or(value, |ends| stretch(value, ends));
        let value = stretch(value, (develop.black, develop.white));
        let value = (value * self.gain).min(1.0);
        let value = (value - 0.5).mul_add(self.slope, 0.5).clamp(0.0, 1.0);
        let curve = |amount: i8, weight: f64| f64::from(amount) / 100.0 * 0.25 * weight;
        let shadows = curve(develop.shadows, 6.75 * value * (1.0 - value).powi(2));
        let mids = curve(develop.midtones, 4.0 * value * (1.0 - value));
        let highs = curve(develop.highlights, 6.75 * value.powi(2) * (1.0 - value));
        self.line.at((value + shadows + mids + highs).clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

fn level_fraction(level: usize) -> f64 {
    f64::from(u8::try_from(level).unwrap_or(u8::MAX)) / 255.0
}

fn deep_fraction(level: u16) -> f64 {
    f64::from(level) / 65_535.0
}

fn deep_level(value: f64) -> u16 {
    u16::saturating_from((value.clamp(0.0, 1.0) * 65_535.0).round())
}

fn level_byte(value: f64) -> u8 {
    u8::saturating_from((value.clamp(0.0, 1.0) * 255.0).round())
}

/// The last step of developing: saturation, warmth and the finish, pixel by
/// pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    saturation: f32,
    warmth: f32,
    finish: Finish,
}

impl Grade {
    /// Whether grading leaves every colour as it is.
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        (self.saturation - 1.0).abs() < f32::EPSILON
            && self.warmth.abs() < f32::EPSILON
            && self.finish == Finish::Colour
    }

    /// Saturation as a factor, warmth in levels added to red and taken
    /// from blue, and the finish: what a shader needs to grade alike.
    #[must_use]
    pub const fn parts(&self) -> (f32, f32, Finish) {
        (self.saturation, self.warmth, self.finish)
    }

    /// The pixel, graded.
    pub fn apply(&self, rgb: [u8; 3]) -> [u8; 3] {
        self.apply_levels(rgb.map(f32::from)).map(byte)
    }

    /// As [`Self::apply`], for levels from 0 to 255 with fractions, as a
    /// picture of more than 8 bits a channel has them. The result is not
    /// clamped.
    #[must_use]
    pub fn apply_levels(&self, [r, g, b]: [f32; 3]) -> [f32; 3] {
        let grey = 0.114f32.mul_add(b, 0.299f32.mul_add(r, 0.587 * g));
        match self.finish {
            Finish::BlackWhite => [grey; 3],
            Finish::Sepia => [grey.mul_add(1.07, 8.0), grey.mul_add(0.95, 2.0), grey * 0.76],
            Finish::Colour => {
                let mix = |c: f32| (c - grey).mul_add(self.saturation, grey);
                [mix(r) + self.warmth, mix(g), mix(b) - self.warmth]
            }
        }
    }
}

fn byte(value: f32) -> u8 {
    u8::saturating_from(value.clamp(0.0, 255.0).round())
}
