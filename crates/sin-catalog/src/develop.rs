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
pub use hues::{BANDS, Bands, Neutral, Part};
pub use local::{Area, Local};
pub use mend::{Mend, Patch, Point};
pub use optics::{Lens, Optic, Optics, Reading, Warp};
pub use preset::Preset;
pub use profile::{Bend, Fitted, Fringe, Profile, Term};
use sin_cast::{NearestFrom, SaturatingFrom};
pub(crate) use written::{NAMES, properties, take};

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

/// One change to a recipe, applied to every chosen photo alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adjust {
    /// Crops to this part of the straightened picture, or takes the crop off.
    Crop(Option<Crop>),
    /// Straightens by this many tenths of a degree clockwise, within the most
    /// allowed.
    Straighten(i16),
    /// Fixes a red eye.
    AddRedEye(Spot),
    /// Takes every red-eye fix away.
    ClearRedEye,
    /// Heals or covers a blemish.
    AddPatch(Patch),
    /// Takes the last patch away.
    UndoPatch,
    /// Takes every patch away.
    ClearPatches,
    /// Turns automatic contrast on or off.
    AutoContrast(bool),
    /// Turns automatic colour on or off.
    AutoColour(bool),
    /// Automatic contrast and colour together, as Picasa's I'm Feeling Lucky.
    Lucky,
    /// Sets the exposure slider.
    Exposure(i8),
    /// Sets the contrast slider.
    Contrast(i8),
    /// Sets the shadows slider.
    Shadows(i8),
    /// Sets the midtones slider.
    Midtones(i8),
    /// Sets the highlights slider.
    Highlights(i8),
    /// Sets the saturation slider.
    Saturation(i8),
    /// Sets the warmth slider.
    Warmth(i8),
    /// Maps these input levels to black and white, if the first is below the
    /// second.
    Levels(u8, u8),
    /// Sets sharpening, up to 100.
    Sharpen(u8),
    /// Finishes in colour, black and white, or sepia.
    Finish(Finish),
    /// Sets the tone curve.
    Curve(Curve),
    /// Adds a local adjustment.
    AddLocal(Local),
    /// Replaces the local adjustment at an index.
    SetLocal(usize, Local),
    /// Takes away the local adjustment at an index.
    RemoveLocal(usize),
    /// Changes one effect.
    Effect(Effect),
    /// White balance from a picked colour, or none for the camera's own.
    Neutral(Option<Neutral>),
    /// One band's hue, saturation or lightness.
    Band(usize, Part, i8),
    /// Every band of hues back as the camera gave it.
    ClearBands,
    /// Sets noise reduction, up to 100.
    Noise(u8),
    /// Sets the clarity slider.
    Clarity(i8),
    /// Sets the dehaze slider.
    Dehaze(i8),
    /// Changes one lens or perspective correction.
    Optic(Optic),
    /// Replaces the whole recipe: pasting, or resetting with the default.
    All(Develop),
    /// Gives a preset's look, keeping each photo's crop, straightening and
    /// what is placed on its picture.
    Look(Develop),
}

fn slider(value: i8) -> i8 {
    value.clamp(-100, 100)
}

impl Adjust {
    /// Makes the change to `develop`, keeping each value within its range.
    pub fn apply(&self, develop: &mut Develop) {
        match self {
            Self::Curve(curve) => develop.curve.clone_from(curve),
            Self::AddLocal(local) => develop.local.push(local.clamped()),
            Self::SetLocal(at, local) => set_local(develop, *at, *local),
            Self::RemoveLocal(at) => remove_local(develop, *at),
            Self::Effect(effect) => effect.apply(&mut develop.effects),
            Self::Optic(optic) => optic.apply(&mut develop.optics),
            Self::All(all) => develop.clone_from(all),
            Self::Look(look) => *develop = develop.with_look(look),
            other => other.apply_retouch(develop),
        }
    }

    /// The crop, the tilt, red eyes and healing patches.
    fn apply_retouch(&self, develop: &mut Develop) {
        match self {
            Self::Crop(crop) => develop.crop = *crop,
            Self::Straighten(tilt) => develop.straighten = (*tilt).clamp(-MOST_TILT, MOST_TILT),
            Self::AddRedEye(spot) => develop.red_eye.push(*spot),
            Self::ClearRedEye => develop.red_eye.clear(),
            Self::AddPatch(patch) => develop.patches.push(*patch),
            Self::UndoPatch => drop(develop.patches.pop()),
            Self::ClearPatches => develop.patches.clear(),
            tone => tone.apply_tone(develop),
        }
    }

    /// The automatic fixes, levels, sharpening and finish.
    fn apply_tone(&self, develop: &mut Develop) {
        match self {
            Self::AutoContrast(on) => develop.auto_contrast = *on,
            Self::AutoColour(on) => develop.auto_colour = *on,
            Self::Lucky => (develop.auto_contrast, develop.auto_colour) = (true, true),
            Self::Levels(black, white) => levels(develop, *black, *white),
            Self::Sharpen(v) => develop.sharpen = (*v).min(100),
            Self::Finish(finish) => develop.finish = *finish,
            other => other.apply_slider(develop),
        }
    }

    /// The light and colour sliders.
    fn apply_slider(&self, develop: &mut Develop) {
        match self {
            Self::Exposure(v) => develop.exposure = slider(*v),
            Self::Contrast(v) => develop.contrast = slider(*v),
            Self::Shadows(v) => develop.shadows = slider(*v),
            Self::Midtones(v) => develop.midtones = slider(*v),
            Self::Highlights(v) => develop.highlights = slider(*v),
            Self::Saturation(v) => develop.saturation = slider(*v),
            Self::Warmth(v) => develop.warmth = slider(*v),
            other => other.apply_detail(develop),
        }
    }

    fn apply_detail(&self, develop: &mut Develop) {
        match self {
            Self::Neutral(neutral) => develop.neutral = *neutral,
            Self::Band(band, part, v) => develop.bands.set(*band, *part, *v),
            Self::ClearBands => develop.bands = Bands::default(),
            Self::Noise(v) => develop.noise = (*v).min(100),
            Self::Clarity(v) => develop.clarity = slider(*v),
            Self::Dehaze(v) => develop.dehaze = slider(*v),
            _ => {}
        }
    }
}

fn remove_local(develop: &mut Develop, at: usize) {
    if at < develop.local.len() {
        develop.local.remove(at);
    }
}

fn set_local(develop: &mut Develop, at: usize, local: Local) {
    if let Some(slot) = develop.local.get_mut(at) {
        *slot = local.clamped();
    }
}

const fn levels(develop: &mut Develop, black: u8, white: u8) {
    if black < white {
        (develop.black, develop.white) = (black, white);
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

    /// The straightening in degrees, clockwise.
    #[must_use]
    pub fn tilt_degrees(&self) -> f64 {
        f64::from(self.straighten) / 10.0
    }

    /// Size of the developed picture for a camera picture of `width` by
    /// `height`: the crop is all that changes it.
    #[must_use]
    pub fn shape(&self, width: f64, height: f64) -> (f64, f64) {
        self.crop.map_or((width, height), |c| (width * c.width(), height * c.height()))
    }

    /// Where a point of the developed picture (fractions, before the user's
    /// quarter turns) lies on the camera picture of `width` by `height`.
    #[must_use]
    pub fn source_point(&self, point: (f64, f64), (width, height): (f64, f64)) -> (f64, f64) {
        let (x, y) = self.mapping(width, height).source(point);
        (x / width, y / height)
    }

    /// Where a point of the camera picture of `width` by `height`, given as
    /// fractions, lies on the developed picture: the way back from
    /// [`Self::source_point`]. Points cropped away fall outside 0 to 1.
    #[must_use]
    pub fn place_point(&self, (x, y): (f64, f64), (width, height): (f64, f64)) -> (f64, f64) {
        self.mapping(width, height).place((x * width, y * height))
    }

    /// How big the camera picture is, in proportion, for a developed
    /// picture of `width` by `height`.
    #[must_use]
    pub fn camera_shape(&self, width: f64, height: f64) -> (f64, f64) {
        self.crop.map_or((width, height), |c| (width / c.width(), height / c.height()))
    }

    /// How the developed picture's points are found on a camera picture of
    /// `width` by `height`.
    pub fn mapping(&self, width: f64, height: f64) -> Mapping {
        Mapping {
            crop: self.crop.map_or([0.0, 0.0, 1.0, 1.0], Crop::edges),
            turn: Straighten::new(self.tilt_degrees(), width, height),
            size: (width, height),
            warp: self.optics.warp(width, height),
        }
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

    /// Where a circle on the camera picture, its centre and radius as
    /// fractions as a [`Spot`] holds them, falls on a developed picture of
    /// `width` by `height` pixels: centre and radius in pixels.
    #[must_use]
    pub fn placed_circle(&self, spot: Spot, (width, height): (f64, f64)) -> [f64; 3] {
        let camera = self.camera_shape(width, height);
        let [x, y, radius] = spot.parts();
        let (px, py) = self.place_point((x, y), camera);
        let zoom = self.mapping(camera.0, camera.1).zoom();
        [px * width, py * height, radius * camera.0.min(camera.1) * zoom]
    }
}

/// Where each point of the developed picture comes from on the camera
/// picture: back through the crop, the straightening and the lens and
/// perspective corrections.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    crop: [f64; 4],
    turn: Straighten,
    size: (f64, f64),
    warp: Option<Warp>,
}

impl Mapping {
    /// The camera-picture position, in pixels, under a point of the
    /// developed picture given as fractions.
    #[must_use]
    pub fn source(&self, point: (f64, f64)) -> (f64, f64) {
        let straight = self.straight(point);
        self.warp.map_or(straight, |warp| warp.source(straight))
    }

    /// The position on the corrected picture, before its bend is undone.
    fn straight(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [left, top, right, bottom] = self.crop;
        let x = x.mul_add(right - left, left) * self.size.0;
        let y = y.mul_add(bottom - top, top) * self.size.1;
        self.turn.source(x, y)
    }

    /// The point of the developed picture, as fractions, over a camera
    /// position in pixels. The bend is undone first; cropping and
    /// straightening are both a turn, a stretch and a shift, so three
    /// points of `straight` undo them.
    #[must_use]
    pub fn place(&self, point: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.warp.map_or(point, |warp| warp.place(point));
        let origin = self.straight((0.0, 0.0));
        let across = self.straight((1.0, 0.0));
        let down = self.straight((0.0, 1.0));
        let (ax, ay) = (across.0 - origin.0, across.1 - origin.1);
        let (dx, dy) = (down.0 - origin.0, down.1 - origin.1);
        let (px, py) = (x - origin.0, y - origin.1);
        let det = ax.mul_add(dy, -(ay * dx));
        if det.abs() < f64::EPSILON {
            return (px, py);
        }
        (px.mul_add(dy, -(py * dx)) / det, ax.mul_add(py, -(ay * px)) / det)
    }

    /// Whether the picture is not turned.
    #[must_use]
    pub fn is_level(&self) -> bool {
        self.turn.is_level()
    }

    /// Whether the picture is only cropped and turned, not bent: where a
    /// point is read from then moves evenly with the point.
    #[must_use]
    pub const fn is_unbent(&self) -> bool {
        self.warp.is_none()
    }

    /// Whether the picture is only cropped: neither turned nor bent.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.turn.is_level() && self.warp.is_none()
    }

    /// How much straightening and the corrections enlarge the picture.
    #[must_use]
    pub fn zoom(&self) -> f64 {
        self.turn.scale * self.warp.map_or(1.0, |warp| warp.zoom())
    }

    /// The crop's edges as fractions: left, top, right, bottom.
    #[must_use]
    pub const fn crop(&self) -> [f64; 4] {
        self.crop
    }
}

/// Turning a picture about its centre, enlarged just enough that no empty
/// corner shows, as Picasa and Lightroom straighten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straighten {
    cos: f64,
    sin: f64,
    scale: f64,
    centre: (f64, f64),
}

impl Straighten {
    /// A turn of `degrees` clockwise of a picture of `width` by `height`.
    #[must_use]
    pub fn new(degrees: f64, width: f64, height: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let long = width.max(height) / width.min(height).max(1.0);
        let scale = long.mul_add(sin.abs(), cos.abs());
        Self { cos, sin, scale, centre: (width / 2.0, height / 2.0) }
    }

    /// Whether the turn is none.
    #[must_use]
    pub fn is_level(&self) -> bool {
        self.sin.abs() < 1e-9
    }

    /// The camera-picture pixel shown at output pixel (x, y).
    #[must_use]
    pub fn source(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = ((x - self.centre.0) / self.scale, (y - self.centre.1) / self.scale);
        let sx = self.cos.mul_add(dx, self.sin * dy);
        let sy = (-self.sin).mul_add(dx, self.cos * dy);
        (sx + self.centre.0, sy + self.centre.1)
    }
}

/// Counts per level of red, green and blue, for the automatic fixes.
pub type Levels = [[u32; 256]; 3];

/// The darkest and lightest levels a channel is stretched from, when an
/// automatic fix is on.
type Ends = Option<(u8, u8)>;

/// The darkest and lightest levels, ignoring the outer half percent.
fn ends(counts: &[u32; 256]) -> (u8, u8) {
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

fn stretch(value: f64, (low, high): (u8, u8)) -> f64 {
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

#[cfg(test)]
mod tests;
