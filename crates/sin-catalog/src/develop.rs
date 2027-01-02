//! Non-destructive edits: a recipe kept in the sidecar and applied each time
//! the photo is shown or exported. The file itself never changes.
//!
//! Geometry works on the photo as it comes from the camera, before the
//! user's quarter turns: red-eye fixes and patches first, then the lens
//! and perspective corrections, straightening, and the crop. Noise
//! reduction and dehazing follow, then tone and colour, with the white
//! balance first and the curve and the colour by hue last among them,
//! then clarity, the local adjustments, the effects and sharpening.

mod curve;
mod effects;
mod hues;
pub mod lightroom;
mod local;
mod mend;
mod optics;
mod preset;
mod profile;
mod written;

pub use curve::{Curve, Line};
pub use effects::{Effect, Effects, Tint, hue_colour};
pub use hues::{BANDS, Bands, Blend, Neutral, Part};
pub use local::{Area, Local};
pub use mend::{Mend, Patch, Point};
pub use optics::{Lens, Optic, Optics, Reading, Warp};
pub use preset::Preset;
pub use profile::{Bend, Fitted, Fringe, Profile, Term};
use sin_cast::SaturatingFrom;
pub(crate) use written::{NAMES, properties, take};

mod tone;
pub use tone::{Grade, Levels, Mix};

mod geometry;
pub use geometry::{Mapping, Straighten};

mod adjust;
pub use adjust::Adjust;
use adjust::levels;

/// Fractions are kept in ten-thousandths, so recipes compare and hash.
pub const WHOLE: u16 = 10_000;

/// The widest straightening, in tenths of a degree.
pub const MOST_TILT: i16 = 450;

fn tenths(value: f64) -> Option<u16> {
    (value.is_finite() && (0.0..=1.0).contains(&value)).then(|| fraction_to_units(value))
}

fn fraction_to_units(value: f64) -> u16 {
    u16::saturating_from((value * f64::from(WHOLE)).round())
}

fn units(value: u16) -> f64 {
    f64::from(value) / f64::from(WHOLE)
}

/// A crop as fractions of the straightened picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Crop {
    left: u16,
    top: u16,
    right: u16,
    bottom: u16,
}

impl Crop {
    /// At least one percent each way, inside the picture.
    #[must_use]
    pub fn new(left: f64, top: f64, right: f64, bottom: f64) -> Option<Self> {
        let crop = Self {
            left: tenths(left)?,
            top: tenths(top)?,
            right: tenths(right)?,
            bottom: tenths(bottom)?,
        };
        let room = WHOLE / 100;
        (crop.right >= crop.left + room && crop.bottom >= crop.top + room).then_some(crop)
    }

    /// Left, top, right and bottom edges as fractions.
    pub fn edges(self) -> [f64; 4] {
        [self.left, self.top, self.right, self.bottom].map(units)
    }

    /// The crop's width, as a fraction of the picture's.
    #[must_use]
    pub fn width(self) -> f64 {
        units(self.right - self.left)
    }

    /// The crop's height, as a fraction of the picture's.
    #[must_use]
    pub fn height(self) -> f64 {
        units(self.bottom - self.top)
    }
}

/// A red-eye fix: a circle on the photo as it comes from the camera. The
/// radius is a fraction of the shorter side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Spot {
    x: u16,
    y: u16,
    radius: u16,
}

impl Spot {
    /// The circle at these fractions across and down, of this radius; none if
    /// any is out of range or the radius is nought.
    #[must_use]
    pub fn new(x: f64, y: f64, radius: f64) -> Option<Self> {
        let spot = Self { x: tenths(x)?, y: tenths(y)?, radius: tenths(radius)? };
        (spot.radius > 0).then_some(spot)
    }

    /// Centre and radius as fractions.
    pub fn parts(self) -> [f64; 3] {
        [self.x, self.y, self.radius].map(units)
    }
}

/// How the colours are finished.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Finish {
    /// In colour.
    #[default]
    Colour,
    /// In shades of grey.
    BlackWhite,
    /// In the warm browns of an old print.
    Sepia,
}

impl Finish {
    /// Every finish, in the order a menu shows them.
    pub const ALL: [Self; 3] = [Self::Colour, Self::BlackWhite, Self::Sepia];

    /// The finish as a menu shows it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Colour => "Colour",
            Self::BlackWhite => "Black & white",
            Self::Sepia => "Sepia",
        }
    }

    const fn code(self) -> &'static str {
        match self {
            Self::Colour => "colour",
            Self::BlackWhite => "bw",
            Self::Sepia => "sepia",
        }
    }
}

/// Every adjustment the user made to one photo.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Develop {
    /// The part of the straightened picture kept, if cropped.
    pub crop: Option<Crop>,
    /// Tenths of a degree, clockwise.
    pub straighten: i16,
    /// The red eyes fixed.
    pub red_eye: Vec<Spot>,
    /// Blemishes healed or covered, in the order they were made.
    pub patches: Vec<Patch>,
    /// Whether the darkest and lightest levels are stretched to black and
    /// white.
    pub auto_contrast: bool,
    /// Whether a colour cast is taken out.
    pub auto_colour: bool,
    /// The sliders run from -100 to 100, zero meaning untouched.
    pub exposure: i8,
    /// Contrast.
    pub contrast: i8,
    /// Light in the shadows.
    pub shadows: i8,
    /// Light in the middle tones.
    pub midtones: i8,
    /// Light in the highlights.
    pub highlights: i8,
    /// How colourful the photo is.
    pub saturation: i8,
    /// How warm the photo is: above nought more yellow, below more blue.
    pub warmth: i8,
    /// Input levels mapped to black and to white.
    pub black: u8,
    /// The input level mapped to white.
    pub white: u8,
    /// 0 to 100.
    pub sharpen: u8,
    /// How the colours are finished.
    pub finish: Finish,
    /// A tone curve, after every other tone adjustment.
    pub curve: Curve,
    /// Light and colour changed in parts of the photo, in order.
    pub local: Vec<Local>,
    /// Vignette, grain and the other effects.
    pub effects: Effects,
    /// White balance picked from something that should be grey.
    pub neutral: Option<Neutral>,
    /// Colour changed by hue.
    pub bands: Bands,
    /// Noise smoothed away, from 0 to 100.
    pub noise: u8,
    /// Contrast of the middle-sized detail, from -100 to 100.
    pub clarity: i8,
    /// Haze taken away above nought, added below, from -100 to 100.
    pub dehaze: i8,
    /// Corrections for the lens and for the camera's tilt.
    pub optics: Optics,
}

impl Default for Develop {
    #[expect(clippy::too_many_lines, reason = "one line per field")]
    fn default() -> Self {
        Self {
            crop: None,
            straighten: 0,
            red_eye: Vec::new(),
            patches: Vec::new(),
            auto_contrast: false,
            auto_colour: false,
            exposure: 0,
            contrast: 0,
            shadows: 0,
            midtones: 0,
            highlights: 0,
            saturation: 0,
            warmth: 0,
            black: 0,
            white: 255,
            sharpen: 0,
            finish: Finish::Colour,
            curve: Curve::default(),
            local: Vec::new(),
            effects: Effects::default(),
            neutral: None,
            bands: Bands::default(),
            noise: 0,
            clarity: 0,
            dehaze: 0,
            optics: Optics::default(),
        }
    }
}

impl Develop {
    /// Whether the photo has no edits.
    #[must_use]
    pub fn is_untouched(&self) -> bool {
        *self == Self::default()
    }

    /// The recipe without its crop: what the crop tool shows.
    #[must_use]
    pub fn uncropped(&self) -> Self {
        Self { crop: None, ..self.clone() }
    }

    /// Whether the tone tables and the colour step leave every pixel be.
    #[must_use]
    pub fn tone_is_untouched(&self) -> bool {
        let tone = Self {
            crop: None,
            straighten: 0,
            red_eye: Vec::new(),
            patches: Vec::new(),
            sharpen: 0,
            local: Vec::new(),
            effects: Effects::default(),
            noise: 0,
            clarity: 0,
            dehaze: 0,
            optics: Optics::default(),
            ..self.clone()
        };
        tone.is_untouched()
    }

    /// Whether drawing needs steps only the CPU takes: red-eye, patches,
    /// local adjustments, the effects, colour by hue, the detail tools and
    /// the lens corrections. Otherwise a graphics card can draw the whole
    /// recipe.
    #[must_use]
    pub fn needs_the_cpu(&self) -> bool {
        let local = !self.patches.is_empty() || !self.local.is_empty();
        let detail = self.noise > 0 || self.clarity != 0 || self.dehaze != 0;
        let colour = !self.bands.is_none() || !self.optics.is_none();
        !self.red_eye.is_empty() || local || !self.effects.is_none() || detail || colour
    }
}

#[cfg(test)]
pub(crate) mod tests;
