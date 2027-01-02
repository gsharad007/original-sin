//! Editing photos: crop, straighten, red-eye, healing and cloning, tone,
//! colour and white balance, detail, lens corrections, local adjustments
//! and effects.
//!
//! These are Picasa's basic fixes, tuning and effects, with a tone curve.
//! Edits are a recipe kept in the sidecar and drawn each time the photo is
//! shown or exported; the file never changes.

use std::path::PathBuf;

use sin_catalog::Edit;
use sin_catalog::develop::{Adjust, Crop, Develop, Point, Preset, Spot};

use super::history::{Last, Step};
use super::{Cmd, Library};

mod lens_profiles;
mod presets;
mod red_eyes;

pub(crate) use lens_profiles::Photo;

mod press;

/// What a press on the photo in the viewer does while editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Crop,
    RedEye,
    /// Each press covers a blemish from the best match nearby.
    Heal,
    /// One press picks the part to copy, the next covers a spot with it.
    Clone,
    /// Where the focal black and white keeps its colour.
    Focal,
    /// A drag draws a circle to change, from its middle outwards.
    Radial,
    /// A drag draws a change fading from where it starts to where it ends.
    Graduated,
    /// A press on a part that should be grey or white balances the colours
    /// to it.
    Neutral,
}

/// How big focal black and white's circle starts, as a fraction of the
/// photo's shorter side.
pub(crate) const FOCAL_SIZE: f64 = 0.25;

/// Shapes the crop can be held to, in the photo's own orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aspect {
    #[default]
    Free,
    Photo,
    Square,
    FourByThree,
    ThreeByTwo,
    SixteenByNine,
    FiveByFour,
}

impl Aspect {
    pub const ALL: [Self; 7] = [
        Self::Free,
        Self::Photo,
        Self::Square,
        Self::FourByThree,
        Self::ThreeByTwo,
        Self::SixteenByNine,
        Self::FiveByFour,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Free => "Any shape",
            Self::Photo => "As the photo",
            Self::Square => "Square",
            Self::FourByThree => "4 \u{d7} 3",
            Self::ThreeByTwo => "3 \u{d7} 2 (6 \u{d7} 4 print)",
            Self::SixteenByNine => "16 \u{d7} 9",
            Self::FiveByFour => "5 \u{d7} 4 (10 \u{d7} 8 print)",
        }
    }

    /// Width over height on screen for a picture of `shape`, or `None` when
    /// any shape will do. Long sides follow the picture's long side.
    #[must_use]
    pub fn ratio(self, shape: (f64, f64)) -> Option<f64> {
        let long = match self {
            Self::Free => return None,
            Self::Photo => return Some(shape.0 / shape.1.max(1.0)),
            Self::Square => 1.0,
            Self::FourByThree => 4.0 / 3.0,
            Self::ThreeByTwo => 1.5,
            Self::SixteenByNine => 16.0 / 9.0,
            Self::FiveByFour => 1.25,
        };
        Some(if shape.0 >= shape.1 { long } else { 1.0 / long })
    }
}

/// The edit panel and what is half done in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retouch {
    pub open: bool,
    pub brush: Option<Brush>,
    pub aspect: Aspect,
    /// The crop being drawn, until applied.
    pub crop: Option<Crop>,
    /// The recipe while a slider moves, shown but not yet saved.
    pub draft: Option<Develop>,
    /// The photo without its edits, for comparing.
    pub original: bool,
    /// Size of a red-eye fix or a patch, in percent of the shorter side
    /// shown.
    pub spot: u8,
    /// The part the clone brush copies from, once picked.
    pub source: Option<Point>,
    /// The local adjustment whose sliders show.
    pub chosen: Option<usize>,
    /// Edits copied from one photo to paste on others.
    pub copied: Option<Develop>,
    /// Looks kept by name, kept between runs.
    pub presets: Vec<Preset>,
    /// Presets forgotten, each with where it was, to bring back; the last
    /// one forgotten is the last here.
    pub forgotten: Vec<(usize, Preset)>,
    /// The name being typed for a new preset.
    pub preset_name: String,
}

impl Default for Retouch {
    fn default() -> Self {
        Self {
            open: false,
            brush: None,
            aspect: Aspect::Free,
            crop: None,
            draft: None,
            original: false,
            spot: 3,
            source: None,
            chosen: None,
            copied: None,
            presets: Vec::new(),
            forgotten: Vec::new(),
            preset_name: String::new(),
        }
    }
}

impl Retouch {
    /// What stays for another library: the presets.
    pub(super) fn kept(&mut self) -> Self {
        Self { presets: std::mem::take(&mut self.presets), ..Self::default() }
    }

    /// Drops whatever was half done to the photo being left.
    pub(super) fn leave_photo(&mut self) {
        self.brush = None;
        self.crop = None;
        self.source = None;
        self.chosen = None;
        self.draft = None;
        self.original = false;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Panel(bool),
    Brush(Option<Brush>),
    Aspect(Aspect),
    DrawCrop(Crop),
    ApplyCrop,
    /// A slider moving: shown at once, saved when let go.
    Preview(Adjust),
    Adjust(Adjust),
    /// A press with the brush, as fractions of the picture shown before
    /// the user's quarter turns, on a picture `shown` pixels big.
    Press {
        point: (f64, f64),
        shown: (f64, f64),
    },
    /// A drag with the radial or graduated brush, from one point to
    /// another, as [`Msg::Press`] gives them.
    Drawn {
        from: (f64, f64),
        to: (f64, f64),
        shown: (f64, f64),
    },
    /// The colour of the photo at `path` where the white balance was
    /// picked, from 0 to 255, if the point was on it.
    Sampled {
        path: PathBuf,
        colour: Option<[f64; 3]>,
    },
    /// Looks for the red eyes of the photo shown.
    FindRedEyes,
    /// The red-eye fixes found for the photo at `path`, or why none could
    /// be looked for.
    RedEyes {
        path: PathBuf,
        found: Result<Vec<Spot>, String>,
    },
    /// Looks for the profiles of the chosen photos' lenses.
    FindLensProfiles,
    /// The profile found for each photo, or why none was.
    LensProfiles(Vec<(Photo, Result<sin_catalog::lenses::Found, String>)>),
    /// Shows the sliders of one local adjustment, or none.
    Choose(Option<usize>),
    SpotSize(u8),
    Original(bool),
    Copy,
    Paste,
    /// The name typed for a new preset.
    PresetName(String),
    /// Keeps the current photo's look under the name typed.
    SavePreset,
    /// Gives a preset's look to the chosen photos.
    ApplyPreset(usize),
    ForgetPreset(usize),
    /// Brings back the preset forgotten last.
    BringBackPreset,
}

impl Library {
    pub(super) fn retouch(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::ApplyCrop => self.apply_crop(),
            Msg::Adjust(adjust) => self.adjust(adjust),
            Msg::Press { point, shown } => self.press(point, shown),
            Msg::Drawn { from, to, shown } => self.drawn(from, to, shown),
            Msg::Paste => self.paste_edits(),
            Msg::ApplyPreset(at) => self.apply_preset(at),
            Msg::Sampled { path, colour } => self.balance(&path, colour),
            Msg::Brush(Some(Brush::RedEye)) => {
                self.choose_brush(Some(Brush::RedEye));
                self.first_red_eyes()
            }
            other => self.looked_for(other),
        }
    }

    /// What is looked for on a worker, red eyes and lens profiles, asked
    /// for and found; anything else is settled at once.
    fn looked_for(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::FindRedEyes => self.find_red_eyes(),
            Msg::RedEyes { path, found } => self.red_eyes_found(&path, found),
            Msg::FindLensProfiles => self.find_lens_profiles(),
            Msg::LensProfiles(found) => self.lens_profiles_found(found),
            other => {
                self.settle(other);
                Vec::new()
            }
        }
    }

    fn settle(&mut self, msg: Msg) {
        match msg {
            Msg::Copy => self.copy_edits(),
            Msg::PresetName(name) => self.retouch.preset_name = name,
            Msg::SavePreset => self.save_preset(),
            Msg::ForgetPreset(at) => self.forget_preset(at),
            Msg::BringBackPreset => self.bring_back_preset(),
            other => self.set_panel(other),
        }
    }

    /// The panel opened or closed, and the brush, crop, spot and slider
    /// chosen in it.
    fn set_panel(&mut self, msg: Msg) {
        match msg {
            Msg::Panel(open) => {
                self.retouch.open = open;
                self.retouch.leave_photo();
            }
            Msg::Brush(brush) => self.choose_brush(brush),
            Msg::Aspect(aspect) => self.retouch.aspect = aspect,
            Msg::DrawCrop(crop) => self.retouch.crop = Some(crop),
            Msg::Preview(adjust) => self.preview(&adjust),
            Msg::SpotSize(size) => self.retouch.spot = size.clamp(1, 10),
            Msg::Choose(chosen) => self.retouch.chosen = chosen,
            Msg::Original(on) => self.retouch.original = on,
            _ => {}
        }
    }

    /// The recipe the viewer draws for the photo at `at`: the slider being
    /// moved, the whole frame while cropping, or nothing while comparing.
    pub fn shown_develop(&self, at: usize) -> Develop {
        let Some(entry) = self.catalog.get(at) else { return Develop::default() };
        let editing = self.viewer.as_ref().is_some_and(|v| v.at == at);
        if !editing {
            return entry.meta.develop.clone();
        }
        if self.retouch.original {
            return Develop::default();
        }
        let recipe = self.retouch.draft.clone().unwrap_or_else(|| entry.meta.develop.clone());
        if self.retouch.brush == Some(Brush::Crop) { recipe.uncropped() } else { recipe }
    }

    fn current_develop(&self) -> Option<Develop> {
        Some(self.catalog.get(self.current()?)?.meta.develop.clone())
    }

    fn adjust(&mut self, adjust: Adjust) -> Vec<Cmd> {
        self.retouch.draft = None;
        self.retouch.original = false;
        let edit = Edit::Develop(adjust);
        let before = self.catalog.apply(&self.targets(), &edit);
        self.history.last = Some(Last::Edits(vec![edit]));
        self.remember(Step::metas(before))
    }

    fn preview(&mut self, adjust: &Adjust) {
        let draft = self.retouch.draft.take().or_else(|| self.current_develop());
        self.retouch.draft = draft.map(|mut draft| {
            adjust.apply(&mut draft);
            draft
        });
    }

    fn choose_brush(&mut self, brush: Option<Brush>) {
        self.retouch.brush = brush;
        self.retouch.crop = None;
        self.retouch.source = None;
        if brush == Some(Brush::Crop) {
            let whole = Crop::new(0.0, 0.0, 1.0, 1.0);
            self.retouch.crop = self.current_develop().and_then(|d| d.crop).or(whole);
        }
    }

    fn apply_crop(&mut self) -> Vec<Cmd> {
        let crop = self.retouch.crop.take().filter(|c| c.width() < 1.0 || c.height() < 1.0);
        self.retouch.brush = None;
        self.adjust(Adjust::Crop(crop))
    }

    fn copy_edits(&mut self) {
        let copied = self.current_develop();
        self.notice = Some(match &copied {
            Some(recipe) if !recipe.is_untouched() => {
                "Copied the edits. Choose photos and paste them.".to_owned()
            }
            _ => "This photo has no edits to copy.".to_owned(),
        });
        self.retouch.copied = copied.filter(|recipe| !recipe.is_untouched());
    }

    /// Gives the copied edits to the chosen photos, each keeping its own
    /// lens profile, in one step.
    fn paste_edits(&mut self) -> Vec<Cmd> {
        let Some(copied) = self.retouch.copied.clone() else { return Vec::new() };
        self.retouch.draft = None;
        self.retouch.original = false;
        let mut before = Vec::new();
        for at in self.targets() {
            let own = self.catalog.get(at).and_then(|e| e.meta.develop.optics.profile.clone());
            let mut recipe = copied.clone();
            recipe.optics.profile = own;
            before.extend(self.catalog.apply(&[at], &Edit::Develop(Adjust::All(recipe))));
        }
        self.remember(Step::metas(before))
    }
}

/// How big the camera picture is, in the units of a developed picture
/// `shown` big.
fn camera(recipe: &Develop, shown: (f64, f64)) -> (f64, f64) {
    let [left, top, right, bottom] = recipe.mapping(1.0, 1.0).crop();
    (shown.0 / (right - left), shown.1 / (bottom - top))
}

#[cfg(test)]
mod tests;
