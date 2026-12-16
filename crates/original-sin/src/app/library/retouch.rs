//! Editing photos: crop, straighten, red-eye, healing and cloning, tone,
//! colour and white balance, detail, lens corrections, local adjustments
//! and effects.
//!
//! These are Picasa's basic fixes, tuning and effects, with a tone curve.
//! Edits are a recipe kept in the sidecar and drawn each time the photo is
//! shown or exported; the file never changes.

use std::path::{Path, PathBuf};

use sin_catalog::Edit;
use sin_catalog::develop::{
    Adjust, Area, Crop, Develop, Effect, Local, Neutral, Patch, Point, Preset, Spot,
};

use super::history::Step;
use super::{Cmd, Library};

mod lens_profiles;
mod presets;
mod red_eyes;

pub(crate) use lens_profiles::Photo;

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
            preset_name: String::new(),
        }
    }
}

impl Retouch {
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
        let before = self.catalog.apply(&self.targets(), &Edit::Develop(adjust));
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

    /// A press with a brush, found on the photo as it comes from the
    /// camera and sized by the brush.
    fn press(&mut self, point: (f64, f64), shown: (f64, f64)) -> Vec<Cmd> {
        let Some(recipe) = self.current_develop() else { return Vec::new() };
        let camera = camera(&recipe, shown);
        let (x, y) = recipe.source_point(point, camera);
        if self.retouch.brush == Some(Brush::Neutral) {
            return self.pick_neutral((x, y));
        }
        let seen = shown.0.min(shown.1) / recipe.mapping(camera.0, camera.1).zoom();
        let radius = f64::from(self.retouch.spot) / 100.0 * seen / camera.0.min(camera.1);
        let adjust = self.pressed((x, y), radius, &recipe);
        adjust.map_or_else(Vec::new, |adjust| self.adjust(adjust))
    }

    /// What a press at `(x, y)` on the camera picture does: red-eye fixes
    /// an eye, heal covers a blemish, clone first picks the part to copy
    /// and then covers a spot with it, and focal moves the circle kept in
    /// colour.
    fn pressed(&mut self, (x, y): (f64, f64), radius: f64, recipe: &Develop) -> Option<Adjust> {
        let spot = Spot::new(x, y, radius);
        match self.retouch.brush? {
            Brush::RedEye => spot.map(Adjust::AddRedEye),
            Brush::Heal => spot.map(|spot| Adjust::AddPatch(Patch::heal(spot))),
            Brush::Clone => {
                let Some(from) = self.retouch.source.take() else {
                    self.retouch.source = Point::new(x, y);
                    return None;
                };
                spot.map(|spot| Adjust::AddPatch(Patch::copy(spot, from)))
            }
            Brush::Focal => {
                let radius = recipe.effects.focal.map_or(FOCAL_SIZE, |spot| spot.parts()[2]);
                Spot::new(x, y, radius).map(|spot| Adjust::Effect(Effect::Focal(Some(spot))))
            }
            Brush::Crop | Brush::Radial | Brush::Graduated | Brush::Neutral => None,
        }
    }

    /// Asks for the photo's colour at `point` on the camera picture, to
    /// balance the white to; one press, and the brush is put down.
    fn pick_neutral(&mut self, point: (f64, f64)) -> Vec<Cmd> {
        self.retouch.brush = None;
        let entry = self.current().and_then(|at| self.catalog.get(at));
        let (Some(root), Some(entry)) = (self.root.clone(), entry) else { return Vec::new() };
        vec![Cmd::Sample { root, path: entry.path().to_path_buf(), point }]
    }

    /// Balances the white of the photo still shown to the colour picked on
    /// it, or says why it cannot.
    fn balance(&mut self, path: &Path, colour: Option<[f64; 3]>) -> Vec<Cmd> {
        let entry = self.current().and_then(|at| self.catalog.get(at));
        if entry.is_none_or(|entry| entry.path() != path) {
            return Vec::new();
        }
        let Some(neutral) = colour.and_then(Neutral::picked) else {
            self.notice = Some(
                "That part is too dark or too bright to balance the colours to. Pick a grey or \
                    white part with some light in it."
                    .to_owned(),
            );
            return Vec::new();
        };
        self.adjust(Adjust::Neutral(Some(neutral)))
    }

    /// A drag with the radial or graduated brush adds a local adjustment
    /// and shows its sliders.
    fn drawn(&mut self, from: (f64, f64), to: (f64, f64), shown: (f64, f64)) -> Vec<Cmd> {
        let Some(recipe) = self.current_develop() else { return Vec::new() };
        let camera = camera(&recipe, shown);
        let (start, end) = (recipe.source_point(from, camera), recipe.source_point(to, camera));
        let area = match self.retouch.brush {
            Some(Brush::Radial) => {
                let reach = ((end.0 - start.0) * camera.0).hypot((end.1 - start.1) * camera.1);
                let radius = (reach / camera.0.min(camera.1)).min(1.0);
                Spot::new(start.0, start.1, radius)
                    .map(|spot| Area::Radial { spot, outside: false })
            }
            Some(Brush::Graduated) => {
                let point = |(x, y): (f64, f64)| Point::new(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
                point(start).zip(point(end)).map(|(from, to)| Area::Graduated { from, to })
            }
            _ => None,
        };
        let Some(area) = area.filter(|_| start != end) else { return Vec::new() };
        self.retouch.chosen = Some(recipe.local.len());
        self.adjust(Adjust::AddLocal(Local::new(area)))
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
mod tests {
    use sin_catalog::develop::Finish;

    use super::*;
    use crate::app::library::testing::library;
    use crate::app::library::viewer;

    pub(super) fn viewing(names: &[&str]) -> Library {
        let mut library = library(names);
        library.view(viewer::Msg::Open(0));
        drop(library.retouch(Msg::Panel(true)));
        library
    }

    pub(super) fn recipe(library: &Library, at: usize) -> Develop {
        library.catalog.get(at).expect("entry").meta.develop.clone()
    }

    #[test]
    fn sliders_preview_then_save_once_let_go() {
        let mut library = viewing(&["a.jpg", "b.jpg"]);
        drop(library.retouch(Msg::Preview(Adjust::Exposure(20))));
        assert_eq!(library.shown_develop(0).exposure, 20);
        assert!(recipe(&library, 0).is_untouched(), "nothing saved while dragging");
        let saved = library.retouch(Msg::Adjust(Adjust::Exposure(30)));
        assert!(matches!(&saved[..], [Cmd::Write { .. }]));
        assert_eq!((recipe(&library, 0).exposure, library.retouch.draft.clone()), (30, None));
        assert!(library.history.can_undo());
        drop(library.retouch(Msg::Original(true)));
        assert!(library.shown_develop(0).is_untouched());
        assert_eq!(library.shown_develop(1), Develop::default(), "others show their own");
    }

    #[test]
    fn crops_are_drawn_on_the_whole_frame_then_applied() {
        let mut library = viewing(&["a.jpg"]);
        drop(library.retouch(Msg::Brush(Some(Brush::Crop))));
        assert_eq!(library.retouch.crop, Crop::new(0.0, 0.0, 1.0, 1.0));
        let crop = Crop::new(0.1, 0.1, 0.6, 0.7).expect("crop");
        drop(library.retouch(Msg::DrawCrop(crop)));
        drop(library.retouch(Msg::ApplyCrop));
        assert_eq!(recipe(&library, 0).crop, Some(crop));
        drop(library.retouch(Msg::Brush(Some(Brush::Crop))));
        assert_eq!(library.retouch.crop, Some(crop), "the old crop is the starting point");
        assert!(library.shown_develop(0).crop.is_none(), "the whole frame shows while cropping");
        drop(library.retouch(Msg::DrawCrop(Crop::new(0.0, 0.0, 1.0, 1.0).expect("whole"))));
        drop(library.retouch(Msg::ApplyCrop));
        assert!(recipe(&library, 0).crop.is_none(), "cropping to the whole frame clears it");
    }

    #[test]
    fn red_eye_presses_land_on_the_camera_picture() {
        let mut library = viewing(&["a.jpg"]);
        let press = Msg::Press { point: (0.25, 0.5), shown: (400.0, 200.0) };
        drop(library.retouch(press.clone()));
        assert!(recipe(&library, 0).red_eye.is_empty(), "no brush, no fix");
        drop(library.retouch(Msg::Brush(Some(Brush::RedEye))));
        drop(library.retouch(press));
        let spot = recipe(&library, 0).red_eye[0].parts();
        assert!((spot[0] - 0.25).abs() < 1e-3 && (spot[1] - 0.5).abs() < 1e-3);
        assert!((spot[2] - 0.03).abs() < 1e-3, "three percent of the shorter side");
        drop(library.retouch(Msg::SpotSize(40)));
        assert_eq!(library.retouch.spot, 10);
    }

    #[test]
    fn heal_presses_cover_blemishes_and_clone_presses_take_turns() {
        let mut library = viewing(&["a.jpg"]);
        drop(library.retouch(Msg::Brush(Some(Brush::Heal))));
        drop(library.retouch(Msg::Press { point: (0.25, 0.5), shown: (400.0, 200.0) }));
        let healed = recipe(&library, 0).patches;
        assert!(matches!(healed[..], [Patch { from: None, .. }]), "{healed:?}");
        drop(library.retouch(Msg::Brush(Some(Brush::Clone))));
        drop(library.retouch(Msg::Press { point: (0.75, 0.5), shown: (400.0, 200.0) }));
        let source = library.retouch.source.expect("source").parts();
        assert!((source[0] - 0.75).abs() < 1e-3 && recipe(&library, 0).patches.len() == 1);
        drop(library.retouch(Msg::Press { point: (0.5, 0.5), shown: (400.0, 200.0) }));
        let patches = recipe(&library, 0).patches;
        assert_eq!((patches.len(), library.retouch.source), (2, None), "the source is used up");
        assert!(patches[1].from.is_some_and(|from| (from.parts()[0] - 0.75).abs() < 1e-3));
        drop(library.retouch(Msg::Press { point: (0.75, 0.5), shown: (400.0, 200.0) }));
        drop(library.retouch(Msg::Brush(None)));
        assert_eq!(library.retouch.source, None, "a new brush forgets the source");
    }

    fn drag(from: (f64, f64), to: (f64, f64)) -> Msg {
        Msg::Drawn { from, to, shown: (400.0, 200.0) }
    }

    #[test]
    fn drags_draw_radial_adjustments_and_choose_them() {
        let mut library = viewing(&["a.jpg"]);
        drop(library.retouch(drag((0.5, 0.5), (0.75, 0.5))));
        assert!(recipe(&library, 0).local.is_empty(), "no brush, nothing drawn");
        drop(library.retouch(Msg::Brush(Some(Brush::Radial))));
        drop(library.retouch(drag((0.5, 0.5), (0.75, 0.5))));
        let Area::Radial { spot, .. } = recipe(&library, 0).local[0].area else { panic!("radial") };
        assert!((spot.parts()[2] - 0.5).abs() < 1e-3, "a quarter of 400 is half of 200");
        assert_eq!(library.retouch.chosen, Some(0));
        drop(library.retouch(drag((0.3, 0.3), (0.3, 0.3))));
        assert_eq!(recipe(&library, 0).local.len(), 1, "a drag of no length draws nothing");
        drop(library.retouch(Msg::Choose(None)));
        assert_eq!(library.retouch.chosen, None);
    }

    #[test]
    fn graduated_drags_keep_their_ends_on_the_photo() {
        let mut library = viewing(&["a.jpg"]);
        drop(library.retouch(Msg::Brush(Some(Brush::Graduated))));
        drop(library.retouch(drag((0.5, -0.2), (0.5, 0.4))));
        let Area::Graduated { from, to } = recipe(&library, 0).local[0].area else {
            panic!("graduated")
        };
        assert_eq!((from.parts(), library.retouch.chosen), ([0.5, 0.0], Some(0)));
        assert!((to.parts()[1] - 0.4).abs() < 1e-3);
    }

    #[test]
    fn the_focal_brush_moves_the_circle_kept_in_colour() {
        let mut library = viewing(&["a.jpg"]);
        drop(library.retouch(Msg::Brush(Some(Brush::Focal))));
        drop(library.retouch(Msg::Press { point: (0.5, 0.5), shown: (400.0, 200.0) }));
        let first = recipe(&library, 0).effects.focal.expect("focal").parts();
        assert!((first[2] - FOCAL_SIZE).abs() < 1e-3);
        let size = Spot::new(0.5, 0.5, 0.4).map(|spot| Effect::Focal(Some(spot)));
        drop(library.retouch(Msg::Adjust(Adjust::Effect(size.expect("spot")))));
        drop(library.retouch(Msg::Press { point: (0.2, 0.7), shown: (400.0, 200.0) }));
        let moved = recipe(&library, 0).effects.focal.expect("focal").parts();
        assert!((moved[0] - 0.2).abs() < 1e-3 && (moved[1] - 0.7).abs() < 1e-3);
        assert!((moved[2] - 0.4).abs() < 1e-3, "the size is kept");
    }

    #[test]
    fn edits_copy_and_paste_onto_the_chosen_photos() {
        let mut library = viewing(&["a.jpg", "b.jpg", "c.jpg"]);
        drop(library.retouch(Msg::Copy));
        assert!(library.retouch.copied.is_none() && library.notice.is_some());
        drop(library.retouch(Msg::Adjust(Adjust::Finish(Finish::Sepia))));
        drop(library.retouch(Msg::Copy));
        library.view(viewer::Msg::Close);
        library.selected = [1, 2].into();
        drop(library.retouch(Msg::Paste));
        assert!((1..3).all(|at| recipe(&library, at).finish == Finish::Sepia));
        drop(library.retouch(Msg::Adjust(Adjust::All(Develop::default()))));
        assert!((1..3).all(|at| recipe(&library, at).is_untouched()));
    }

    #[test]
    fn leaving_a_photo_drops_half_done_work() {
        let mut library = viewing(&["a.jpg", "b.jpg"]);
        drop(library.retouch(Msg::Brush(Some(Brush::RedEye))));
        drop(library.retouch(Msg::Preview(Adjust::Warmth(40))));
        drop(library.retouch(Msg::Aspect(Aspect::Square)));
        library.view(viewer::Msg::Step(1));
        assert_eq!((library.retouch.brush, library.retouch.draft.clone()), (None, None));
        assert!(library.retouch.open && library.retouch.aspect == Aspect::Square);
        assert_eq!(Aspect::FourByThree.ratio((300.0, 400.0)), Some(0.75));
        assert_eq!(Aspect::Photo.ratio((300.0, 200.0)), Some(1.5));
        assert!(
            Aspect::ALL.iter().all(|a| !a.name().is_empty())
                && Aspect::Free.ratio((1.0, 1.0)).is_none()
        );
    }

    #[test]
    fn a_white_balance_press_asks_for_the_colour_and_its_answer_balances() {
        let mut library = viewing(&["a.jpg", "b.jpg"]);
        drop(library.retouch(Msg::Brush(Some(Brush::Neutral))));
        let asked = library.retouch(Msg::Press { point: (0.25, 0.5), shown: (400.0, 200.0) });
        let [Cmd::Sample { path, point, .. }] = &asked[..] else { panic!("{asked:?}") };
        assert!((point.0 - 0.25).abs() < 1e-3 && (point.1 - 0.5).abs() < 1e-3);
        assert_eq!(library.retouch.brush, None, "one press, then the brush is put down");
        let path = path.clone();
        let late = Msg::Sampled { path: "/lib/b.jpg".into(), colour: Some([200.0, 150.0, 100.0]) };
        assert!(library.retouch(late).is_empty(), "another photo's answer is dropped");
        for colour in [Some([255.0; 3]), Some([2.0, 90.0, 90.0]), None] {
            library.notice = None;
            drop(library.retouch(Msg::Sampled { path: path.clone(), colour }));
            assert!(recipe(&library, 0).neutral.is_none(), "{colour:?}");
            assert!(library.notice.as_deref().is_some_and(|n| n.contains("too dark")));
        }
        drop(library.retouch(Msg::Sampled { path, colour: Some([200.0, 150.0, 100.0]) }));
        let (red, blue) = recipe(&library, 0).neutral.expect("balanced").parts();
        assert!(red < 1000 && blue > 1000, "warm light cooled: {red} {blue}");
    }
}
