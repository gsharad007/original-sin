//! Non-destructive edits: a recipe kept in the sidecar and applied each time
//! the photo is shown or exported. The file itself never changes.
//!
//! Geometry works on the photo as it comes from the camera, before the
//! user's quarter turns: red-eye fixes first, then straightening, then the
//! crop. Tone and colour follow, then sharpening.

/// Fractions are kept in ten-thousandths, so recipes compare and hash.
pub const WHOLE: u16 = 10_000;

/// The widest straightening, in tenths of a degree.
pub const MOST_TILT: i16 = 450;

fn tenths(value: f64) -> Option<u16> {
    (value.is_finite() && (0.0..=1.0).contains(&value)).then(|| fraction_to_units(value))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "checked to lie in 0..=1 first"
)]
fn fraction_to_units(value: f64) -> u16 {
    (value * f64::from(WHOLE)).round() as u16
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

    pub fn width(self) -> f64 {
        units(self.right - self.left)
    }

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
    pub fn new(x: f64, y: f64, radius: f64) -> Option<Self> {
        let spot = Self { x: tenths(x)?, y: tenths(y)?, radius: tenths(radius)? };
        (spot.radius > 0).then_some(spot)
    }

    /// Centre and radius as fractions.
    pub fn parts(self) -> [f64; 3] {
        [self.x, self.y, self.radius].map(units)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Finish {
    #[default]
    Colour,
    BlackWhite,
    Sepia,
}

impl Finish {
    pub const ALL: [Self; 3] = [Self::Colour, Self::BlackWhite, Self::Sepia];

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
    pub crop: Option<Crop>,
    /// Tenths of a degree, clockwise.
    pub straighten: i16,
    pub red_eye: Vec<Spot>,
    pub auto_contrast: bool,
    pub auto_colour: bool,
    /// The sliders run from -100 to 100, zero meaning untouched.
    pub exposure: i8,
    pub contrast: i8,
    pub shadows: i8,
    pub midtones: i8,
    pub highlights: i8,
    pub saturation: i8,
    pub warmth: i8,
    /// Input levels mapped to black and to white.
    pub black: u8,
    pub white: u8,
    /// 0 to 100.
    pub sharpen: u8,
    pub finish: Finish,
}

impl Default for Develop {
    fn default() -> Self {
        Self {
            crop: None,
            straighten: 0,
            red_eye: Vec::new(),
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
        }
    }
}

/// One change to a recipe, applied to every chosen photo alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adjust {
    Crop(Option<Crop>),
    Straighten(i16),
    AddRedEye(Spot),
    ClearRedEye,
    AutoContrast(bool),
    AutoColour(bool),
    /// Automatic contrast and colour together, as Picasa's I'm Feeling Lucky.
    Lucky,
    Exposure(i8),
    Contrast(i8),
    Shadows(i8),
    Midtones(i8),
    Highlights(i8),
    Saturation(i8),
    Warmth(i8),
    Levels(u8, u8),
    Sharpen(u8),
    Finish(Finish),
    /// Replaces the whole recipe: pasting, or resetting with the default.
    All(Develop),
}

fn slider(value: i8) -> i8 {
    value.clamp(-100, 100)
}

impl Adjust {
    pub fn apply(&self, develop: &mut Develop) {
        match self {
            Self::Crop(crop) => develop.crop = *crop,
            Self::Straighten(tilt) => develop.straighten = (*tilt).clamp(-MOST_TILT, MOST_TILT),
            Self::AddRedEye(spot) => develop.red_eye.push(*spot),
            Self::ClearRedEye => develop.red_eye.clear(),
            Self::AutoContrast(on) => develop.auto_contrast = *on,
            Self::AutoColour(on) => develop.auto_colour = *on,
            Self::Lucky => (develop.auto_contrast, develop.auto_colour) = (true, true),
            Self::Exposure(v) => develop.exposure = slider(*v),
            Self::Contrast(v) => develop.contrast = slider(*v),
            Self::Shadows(v) => develop.shadows = slider(*v),
            Self::Midtones(v) => develop.midtones = slider(*v),
            Self::Highlights(v) => develop.highlights = slider(*v),
            Self::Saturation(v) => develop.saturation = slider(*v),
            Self::Warmth(v) => develop.warmth = slider(*v),
            Self::Levels(black, white) => levels(develop, *black, *white),
            Self::Sharpen(v) => develop.sharpen = (*v).min(100),
            Self::Finish(finish) => develop.finish = *finish,
            Self::All(all) => develop.clone_from(all),
        }
    }
}

const fn levels(develop: &mut Develop, black: u8, white: u8) {
    if black < white {
        (develop.black, develop.white) = (black, white);
    }
}

impl Develop {
    pub fn is_untouched(&self) -> bool {
        *self == Self::default()
    }

    /// The recipe without its crop: what the crop tool shows.
    #[must_use]
    pub fn uncropped(&self) -> Self {
        Self { crop: None, ..self.clone() }
    }

    pub fn tilt_degrees(&self) -> f64 {
        f64::from(self.straighten) / 10.0
    }

    /// Size of the developed picture for a camera picture of `width` by
    /// `height`: the crop is all that changes it.
    pub fn shape(&self, width: f64, height: f64) -> (f64, f64) {
        self.crop.map_or((width, height), |c| (width * c.width(), height * c.height()))
    }

    /// Where a point of the developed picture (fractions, before the user's
    /// quarter turns) lies on the camera picture of `width` by `height`.
    pub fn source_point(&self, point: (f64, f64), (width, height): (f64, f64)) -> (f64, f64) {
        let (x, y) = self.mapping(width, height).source(point);
        (x / width, y / height)
    }

    /// Where a point of the camera picture of `width` by `height`, given as
    /// fractions, lies on the developed picture: the way back from
    /// [`Self::source_point`]. Points cropped away fall outside 0 to 1.
    pub fn place_point(&self, (x, y): (f64, f64), (width, height): (f64, f64)) -> (f64, f64) {
        self.mapping(width, height).place((x * width, y * height))
    }

    /// How big the camera picture is, in proportion, for a developed
    /// picture of `width` by `height`.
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
        }
    }

    pub fn tone_is_untouched(&self) -> bool {
        let touched =
            Self { crop: None, straighten: 0, red_eye: Vec::new(), sharpen: 0, ..self.clone() };
        touched.is_untouched()
    }
}

/// Where each point of the developed picture comes from on the camera
/// picture: back through the crop, then back through the straightening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    crop: [f64; 4],
    turn: Straighten,
    size: (f64, f64),
}

impl Mapping {
    /// The camera-picture position, in pixels, under a point of the
    /// developed picture given as fractions.
    pub fn source(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [left, top, right, bottom] = self.crop;
        let x = x.mul_add(right - left, left) * self.size.0;
        let y = y.mul_add(bottom - top, top) * self.size.1;
        self.turn.source(x, y)
    }

    /// The point of the developed picture, as fractions, over a camera
    /// position in pixels. Cropping and straightening are both a turn, a
    /// stretch and a shift, so three points of [`Self::source`] undo them.
    pub fn place(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let origin = self.source((0.0, 0.0));
        let across = self.source((1.0, 0.0));
        let down = self.source((0.0, 1.0));
        let (ax, ay) = (across.0 - origin.0, across.1 - origin.1);
        let (dx, dy) = (down.0 - origin.0, down.1 - origin.1);
        let (px, py) = (x - origin.0, y - origin.1);
        let det = ax.mul_add(dy, -(ay * dx));
        if det.abs() < f64::EPSILON {
            return (px, py);
        }
        (px.mul_add(dy, -(py * dx)) / det, ax.mul_add(py, -(ay * px)) / det)
    }

    pub fn is_level(&self) -> bool {
        self.turn.is_level()
    }

    /// How much straightening enlarges the picture.
    pub const fn zoom(&self) -> f64 {
        self.turn.scale
    }

    /// The crop's edges as fractions: left, top, right, bottom.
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
    pub fn new(degrees: f64, width: f64, height: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let long = width.max(height) / width.min(height).max(1.0);
        let scale = long.mul_add(sin.abs(), cos.abs());
        Self { cos, sin, scale, centre: (width / 2.0, height / 2.0) }
    }

    pub fn is_level(&self) -> bool {
        self.sin.abs() < 1e-9
    }

    /// The camera-picture pixel shown at output pixel (x, y).
    pub fn source(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = ((x - self.centre.0) / self.scale, (y - self.centre.1) / self.scale);
        let sx = self.cos.mul_add(dx, self.sin * dy);
        let sy = (-self.sin).mul_add(dx, self.cos * dy);
        (sx + self.centre.0, sy + self.centre.1)
    }
}

/// Counts per level of red, green and blue, for the automatic fixes.
pub type Levels = [[u32; 256]; 3];

/// The darkest and lightest levels, ignoring the outer half percent.
fn ends(counts: &[u32; 256]) -> (u8, u8) {
    let total: u64 = counts.iter().map(|&c| u64::from(c)).sum();
    let clip = total / 200;
    let edge = |levels: &[usize]| {
        let mut seen = 0_u64;
        levels.iter().copied().find(|&l| {
            seen += u64::from(counts[l]);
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

fn combined(levels: &Levels) -> [u32; 256] {
    std::array::from_fn(|l| levels[0][l] + levels[1][l] + levels[2][l])
}

fn stretch(value: f64, (low, high): (u8, u8)) -> f64 {
    let (low, high) = (f64::from(low) / 255.0, f64::from(high) / 255.0);
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

impl Develop {
    /// One lookup table per channel for every tone adjustment. `levels` are
    /// the picture's own counts, needed only by the automatic fixes.
    pub fn tables(&self, levels: &Levels) -> [[u8; 256]; 3] {
        let all = ends(&combined(levels));
        std::array::from_fn(|channel| {
            let own = if self.auto_colour { ends(&levels[channel]) } else { all };
            let auto = (self.auto_contrast || self.auto_colour).then_some(own);
            std::array::from_fn(|level| self.tone(level_fraction(level), auto))
        })
    }

    fn tone(&self, value: f64, auto: Option<(u8, u8)>) -> u8 {
        let value = auto.map_or(value, |ends| stretch(value, ends));
        let value = stretch(value, (self.black, self.white));
        let value = (value * (f64::from(self.exposure) / 66.0).exp2()).min(1.0);
        let k = 1.0 + f64::from(self.contrast) / 100.0;
        let value = (value - 0.5).mul_add(k, 0.5).clamp(0.0, 1.0);
        let curve = |amount: i8, weight: f64| f64::from(amount) / 100.0 * 0.25 * weight;
        let shadows = curve(self.shadows, 6.75 * value * (1.0 - value).powi(2));
        let mids = curve(self.midtones, 4.0 * value * (1.0 - value));
        let highs = curve(self.highlights, 6.75 * value.powi(2) * (1.0 - value));
        level_byte(value + shadows + mids + highs)
    }

    /// The colour step that follows the tables: saturation, warmth and the
    /// finish.
    pub fn grade(&self) -> Grade {
        Grade {
            saturation: 1.0 + f32::from(self.saturation) / 100.0,
            warmth: f32::from(self.warmth) * 0.3,
            finish: self.finish,
        }
    }
}

fn level_fraction(level: usize) -> f64 {
    f64::from(u8::try_from(level).unwrap_or(u8::MAX)) / 255.0
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
fn level_byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    saturation: f32,
    warmth: f32,
    finish: Finish,
}

impl Grade {
    pub fn is_neutral(&self) -> bool {
        (self.saturation - 1.0).abs() < f32::EPSILON
            && self.warmth.abs() < f32::EPSILON
            && self.finish == Finish::Colour
    }

    /// Saturation as a factor, warmth in levels added to red and taken
    /// from blue, and the finish: what a shader needs to grade alike.
    pub const fn parts(&self) -> (f32, f32, Finish) {
        (self.saturation, self.warmth, self.finish)
    }

    pub fn apply(&self, [r, g, b]: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = [r, g, b].map(f32::from);
        let grey = 0.114f32.mul_add(b, 0.299f32.mul_add(r, 0.587 * g));
        match self.finish {
            Finish::BlackWhite => [grey; 3].map(byte),
            Finish::Sepia => {
                [grey.mul_add(1.07, 8.0), grey.mul_add(0.95, 2.0), grey * 0.76].map(byte)
            }
            Finish::Colour => {
                let mix = |c: f32| (c - grey).mul_add(self.saturation, grey);
                [mix(r) + self.warmth, mix(g), mix(b) - self.warmth].map(byte)
            }
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
const fn byte(value: f32) -> u8 {
    value.clamp(0.0, 255.0).round() as u8
}

/// The `sin:` properties a recipe is written as.
pub(crate) const NAMES: [&str; 15] = [
    "Crop",
    "Straighten",
    "RedEye",
    "AutoContrast",
    "AutoColour",
    "Exposure",
    "Contrast",
    "Shadows",
    "Midtones",
    "Highlights",
    "Saturation",
    "Warmth",
    "Levels",
    "Sharpen",
    "Finish",
];

type Property = Option<(&'static str, String)>;

/// How a recipe is written to XMP, as `sin:` properties.
pub(crate) fn properties(develop: &Develop) -> Vec<(&'static str, String)> {
    geometry_properties(develop).into_iter().chain(tone_properties(develop)).flatten().collect()
}

fn geometry_properties(develop: &Develop) -> [Property; 4] {
    let spots = develop.red_eye.iter().map(|s| s.parts().map(|p| format!("{p:.4}")).join(","));
    let spots: Vec<String> = spots.collect();
    [
        develop.crop.map(|c| ("sin:Crop", c.edges().map(|e| format!("{e:.4}")).join(","))),
        (develop.straighten != 0)
            .then(|| ("sin:Straighten", format!("{:.1}", develop.tilt_degrees()))),
        (!spots.is_empty()).then(|| ("sin:RedEye", spots.join(";"))),
        (develop.sharpen > 0).then(|| ("sin:Sharpen", develop.sharpen.to_string())),
    ]
}

fn tone_properties(develop: &Develop) -> [Property; 11] {
    let number = |name: &'static str, value: i8| (value != 0).then(|| (name, value.to_string()));
    let on = |name: &'static str, value: bool| value.then(|| (name, "True".to_owned()));
    [
        on("sin:AutoContrast", develop.auto_contrast),
        on("sin:AutoColour", develop.auto_colour),
        number("sin:Exposure", develop.exposure),
        number("sin:Contrast", develop.contrast),
        number("sin:Shadows", develop.shadows),
        number("sin:Midtones", develop.midtones),
        number("sin:Highlights", develop.highlights),
        number("sin:Saturation", develop.saturation),
        number("sin:Warmth", develop.warmth),
        (develop.black, develop.white)
            .ne(&(0, 255))
            .then(|| ("sin:Levels", format!("{},{}", develop.black, develop.white))),
        (develop.finish != Finish::Colour)
            .then(|| ("sin:Finish", develop.finish.code().to_owned())),
    ]
}

fn numbers(text: &str) -> Vec<f64> {
    text.split(',').filter_map(|part| part.trim().parse().ok()).collect()
}

/// Reads one `sin:` property of a recipe; false when it is not one.
pub(crate) fn take(develop: &mut Develop, local: &str, text: &str) -> bool {
    let whole = text.trim().parse::<i16>().ok();
    let adjust = match local {
        "Crop" => Adjust::Crop(crop_of(text)),
        "Straighten" => Adjust::Straighten(tilt_of(text)),
        "RedEye" => return red_eye(develop, text),
        "AutoContrast" => Adjust::AutoContrast(is_true(text)),
        "AutoColour" => Adjust::AutoColour(is_true(text)),
        "Levels" => return levels_of(develop, text),
        "Sharpen" => Adjust::Sharpen(whole.and_then(|v| u8::try_from(v).ok()).unwrap_or(0)),
        "Finish" => Adjust::Finish(finish_of(text)),
        _ => match slider_of(local, whole.unwrap_or(0).clamp(-100, 100)) {
            Some(adjust) => adjust,
            None => return false,
        },
    };
    adjust.apply(develop);
    true
}

fn is_true(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case("true")
}

fn slider_of(local: &str, amount: i16) -> Option<Adjust> {
    let amount = i8::try_from(amount).unwrap_or(0);
    let adjust = match local {
        "Exposure" => Adjust::Exposure,
        "Contrast" => Adjust::Contrast,
        "Shadows" => Adjust::Shadows,
        "Midtones" => Adjust::Midtones,
        "Highlights" => Adjust::Highlights,
        "Saturation" => Adjust::Saturation,
        "Warmth" => Adjust::Warmth,
        _ => return None,
    };
    Some(adjust(amount))
}

fn crop_of(text: &str) -> Option<Crop> {
    let [left, top, right, bottom] = numbers(text)[..] else { return None };
    Crop::new(left, top, right, bottom)
}

#[expect(clippy::cast_possible_truncation, reason = "clamped to the tilt range first")]
fn tilt_of(text: &str) -> i16 {
    let degrees: f64 = text.trim().parse().unwrap_or(0.0);
    let limit = f64::from(MOST_TILT);
    if degrees.is_finite() { (degrees * 10.0).round().clamp(-limit, limit) as i16 } else { 0 }
}

fn red_eye(develop: &mut Develop, text: &str) -> bool {
    for spot in text.split(';') {
        if let [x, y, radius] = numbers(spot)[..] {
            develop.red_eye.extend(Spot::new(x, y, radius));
        }
    }
    true
}

fn levels_of(develop: &mut Develop, text: &str) -> bool {
    let parts: Vec<u8> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    if let [black, white] = parts[..] {
        levels(develop, black, white);
    }
    true
}

fn finish_of(text: &str) -> Finish {
    let text = text.trim();
    Finish::ALL.into_iter().find(|f| f.code().eq_ignore_ascii_case(text)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Levels {
        let mut levels = [[0; 256]; 3];
        for channel in &mut levels {
            for count in &mut channel[64..=192] {
                *count = 10;
            }
        }
        levels
    }

    #[test]
    fn an_untouched_recipe_changes_nothing() {
        let develop = Develop::default();
        assert!(develop.is_untouched() && develop.tone_is_untouched());
        let tables = develop.tables(&flat());
        assert!(tables.iter().all(|t| t.iter().enumerate().all(|(l, &v)| usize::from(v) == l)));
        assert!(develop.grade().is_neutral());
        assert_eq!(develop.grade().apply([10, 120, 250]), [10, 120, 250]);
        assert_eq!(develop.shape(400.0, 300.0), (400.0, 300.0));
    }

    #[test]
    fn automatic_contrast_stretches_to_the_full_range() {
        let develop = Develop { auto_contrast: true, ..Develop::default() };
        let tables = develop.tables(&flat());
        assert!(tables[0][64] < 5 && tables[0][192] > 250);
        assert!(tables[0][100] < tables[0][150]);
        let colour = Develop { auto_colour: true, ..Develop::default() };
        let mut cast = flat();
        cast[2] = [0; 256];
        cast[2][100..=120].fill(10);
        let tables = colour.tables(&cast);
        assert!(tables[2][120] > 250 && tables[0][120] < 200);
    }

    #[test]
    fn sliders_move_tones_the_expected_way() {
        let bright = Develop { exposure: 50, ..Develop::default() }.tables(&flat());
        let dark = Develop { exposure: -50, ..Develop::default() }.tables(&flat());
        assert!(bright[1][100] > 100 && dark[1][100] < 100);
        let punchy = Develop { contrast: 50, ..Develop::default() }.tables(&flat());
        assert!(punchy[0][60] < 60 && punchy[0][200] > 200);
        let lifted = Develop { shadows: 100, ..Develop::default() }.tables(&flat());
        assert!(lifted[0][60] > 60 && lifted[0][255] == 255);
        let levels = Develop { black: 20, white: 200, ..Develop::default() }.tables(&flat());
        assert!(levels[0][20] == 0 && levels[0][200] == 255);
        for adjusted in [&bright, &dark, &punchy, &lifted] {
            assert!(adjusted[0].windows(2).all(|w| w[0] <= w[1]), "tables never fold over");
        }
    }

    #[test]
    fn grades_change_colour() {
        let warm = Develop { warmth: 50, ..Develop::default() }.grade().apply([100, 100, 100]);
        assert!(warm[0] > 100 && warm[2] < 100);
        let grey = Develop { saturation: -100, ..Develop::default() }.grade().apply([200, 50, 50]);
        assert!(grey[0] == grey[1] && grey[1] == grey[2]);
        let bw = Develop { finish: Finish::BlackWhite, ..Develop::default() };
        assert_eq!(bw.grade().apply([255, 255, 255]), [255; 3]);
        let sepia = Develop { finish: Finish::Sepia, ..Develop::default() }.grade().apply([128; 3]);
        assert!(sepia[0] > sepia[1] && sepia[1] > sepia[2]);
    }

    #[test]
    fn crops_and_spots_stay_inside_the_picture() {
        assert!(Crop::new(0.1, 0.1, 0.9, 0.8).is_some());
        assert!(Crop::new(0.5, 0.1, 0.4, 0.8).is_none());
        assert!(Crop::new(0.0, 0.0, 1.2, 1.0).is_none());
        assert!(Crop::new(0.5, 0.5, 0.505, 0.9).is_none());
        assert!(Spot::new(0.5, 0.5, 0.0).is_none() && Spot::new(0.5, 0.5, 0.02).is_some());
        let crop = Crop::new(0.25, 0.0, 0.75, 0.5).expect("crop");
        let develop = Develop { crop: Some(crop), ..Develop::default() };
        assert_eq!(develop.shape(400.0, 200.0), (200.0, 100.0));
        let (x, y) = develop.source_point((0.5, 0.5), (400.0, 200.0));
        assert!((x - 0.5).abs() < 1e-9 && (y - 0.25).abs() < 1e-9);
        let mapping = develop.mapping(400.0, 200.0);
        assert!(mapping.is_level() && (mapping.zoom() - 1.0).abs() < 1e-9);
        let edges = mapping.crop();
        assert!(edges.iter().zip([0.25, 0.0, 0.75, 0.5]).all(|(a, b)| (a - b).abs() < 1e-9));
        assert_eq!(mapping.source((0.0, 0.0)), (100.0, 0.0));
    }

    #[test]
    fn camera_points_find_their_place_on_the_developed_picture() {
        let develop =
            Develop { crop: Crop::new(0.1, 0.2, 0.7, 0.9), straighten: 55, ..Develop::default() };
        let camera = develop.camera_shape(240.0, 280.0);
        assert!((camera.0 - 400.0).abs() < 1e-6 && (camera.1 - 400.0).abs() < 1e-6);
        for point in [(0.0, 0.0), (0.5, 0.5), (0.9, 0.2), (1.2, -0.1)] {
            let (x, y) = develop.source_point(point, camera);
            let back = develop.place_point((x, y), camera);
            assert!((back.0 - point.0).abs() < 1e-9 && (back.1 - point.1).abs() < 1e-9);
        }
        let flat = Develop::default();
        assert_eq!(flat.place_point((0.25, 0.75), (0.0, 0.0)), (0.0, 0.0));
    }

    #[test]
    fn straightening_turns_about_the_centre_and_fills_the_frame() {
        let level = Straighten::new(0.0, 400.0, 300.0);
        assert!(level.is_level());
        assert_eq!(level.source(10.0, 20.0), (10.0, 20.0));
        let turned = Straighten::new(10.0, 400.0, 300.0);
        let centre = turned.source(200.0, 150.0);
        assert!((centre.0 - 200.0).abs() < 1e-9 && (centre.1 - 150.0).abs() < 1e-9);
        for corner in [(0.0, 0.0), (400.0, 0.0), (0.0, 300.0), (400.0, 300.0)] {
            let (x, y) = turned.source(corner.0, corner.1);
            assert!((-1e-6..=400.000_001).contains(&x) && (-1e-6..=300.000_001).contains(&y));
        }
    }

    #[test]
    fn adjustments_clamp_and_replace() {
        let mut develop = Develop::default();
        for adjust in [
            Adjust::Straighten(900),
            Adjust::Exposure(120),
            Adjust::Sharpen(250),
            Adjust::Levels(200, 100),
            Adjust::Lucky,
            Adjust::AddRedEye(Spot::new(0.4, 0.4, 0.02).expect("spot")),
        ] {
            adjust.apply(&mut develop);
        }
        assert_eq!((develop.straighten, develop.exposure, develop.sharpen), (450, 100, 100));
        assert_eq!((develop.black, develop.white, develop.red_eye.len()), (0, 255, 1));
        assert!(develop.auto_contrast && develop.auto_colour);
        assert!(develop.uncropped().crop.is_none());
        Adjust::ClearRedEye.apply(&mut develop);
        Adjust::All(Develop::default()).apply(&mut develop);
        assert!(develop.is_untouched());
    }

    fn everything() -> Develop {
        Develop {
            crop: Crop::new(0.1, 0.2, 0.9, 0.8),
            straighten: -25,
            red_eye: vec![Spot::new(0.3, 0.4, 0.02).expect("spot")],
            auto_contrast: true,
            auto_colour: true,
            exposure: 10,
            contrast: -20,
            shadows: 30,
            midtones: -40,
            highlights: 50,
            saturation: -60,
            warmth: 70,
            black: 5,
            white: 250,
            sharpen: 40,
            finish: Finish::Sepia,
        }
    }

    #[test]
    fn recipes_round_trip_through_their_properties() {
        let develop = everything();
        let mut read = Develop::default();
        for (name, value) in properties(&develop) {
            assert!(take(&mut read, name.trim_start_matches("sin:"), &value), "{name}");
        }
        assert_eq!(read, develop);
        assert!(!take(&mut read, "Favorite", "True"));
        assert_eq!(properties(&Develop::default()), [] as [(&str, String); 0]);
        let written = properties(&develop);
        assert!(written.iter().all(|(name, _)| NAMES.contains(&name.trim_start_matches("sin:"))));
        assert_eq!(written.len(), NAMES.len());
    }
}
