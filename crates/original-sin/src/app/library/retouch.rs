//! Editing photos: crop, straighten, red-eye, tone and colour.
//!
//! These are Picasa's basic fixes and tuning. Edits are a recipe kept in the
//! sidecar and drawn each time the photo is shown or exported; the file
//! never changes.

use sin_catalog::Edit;
use sin_catalog::develop::{Adjust, Crop, Develop, Spot};

use super::history::Step;
use super::{Cmd, Library};

/// What a press on the photo in the viewer does while editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Crop,
    RedEye,
}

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

    pub const fn name(self) -> &'static str {
        match self {
            Self::Free => "Any shape",
            Self::Photo => "As the photo",
            Self::Square => "Square",
            Self::FourByThree => "4 × 3",
            Self::ThreeByTwo => "3 × 2 (6 × 4 print)",
            Self::SixteenByNine => "16 × 9",
            Self::FiveByFour => "5 × 4 (10 × 8 print)",
        }
    }

    /// Width over height on screen for a picture of `shape`, or `None` when
    /// any shape will do. Long sides follow the picture's long side.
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
    /// Size of a red-eye fix, in percent of the shorter side shown.
    pub spot: u8,
    /// Edits copied from one photo to paste on others.
    pub copied: Option<Develop>,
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
            copied: None,
        }
    }
}

impl Retouch {
    /// Drops whatever was half done to the photo being left.
    pub(super) fn leave_photo(&mut self) {
        self.brush = None;
        self.crop = None;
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
    /// A press with the red-eye brush, as fractions of the picture shown
    /// before the user's quarter turns, on a picture `shown` pixels big.
    RedEye {
        point: (f64, f64),
        shown: (f64, f64),
    },
    SpotSize(u8),
    Original(bool),
    Copy,
    Paste,
}

impl Library {
    pub(super) fn retouch(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::ApplyCrop => self.apply_crop(),
            Msg::Adjust(adjust) => self.adjust(adjust),
            Msg::RedEye { point, shown } => self.red_eye(point, shown),
            Msg::Paste => self.paste_edits(),
            other => {
                self.settle(other);
                Vec::new()
            }
        }
    }

    fn settle(&mut self, msg: Msg) {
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
            Msg::Original(on) => self.retouch.original = on,
            Msg::Copy => self.copy_edits(),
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

    /// Fixes a red eye where the brush was pressed, sized by the brush.
    fn red_eye(&mut self, point: (f64, f64), shown: (f64, f64)) -> Vec<Cmd> {
        let Some(recipe) = self.current_develop() else { return Vec::new() };
        let mapping = recipe.mapping(1.0, 1.0);
        let [left, top, right, bottom] = mapping.crop();
        let camera = (shown.0 / (right - left), shown.1 / (bottom - top));
        let (x, y) = recipe.source_point(point, camera);
        let seen = shown.0.min(shown.1) / recipe.mapping(camera.0, camera.1).zoom();
        let radius = f64::from(self.retouch.spot) / 100.0 * seen / camera.0.min(camera.1);
        Spot::new(x, y, radius).map_or_else(Vec::new, |spot| self.adjust(Adjust::AddRedEye(spot)))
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

    fn paste_edits(&mut self) -> Vec<Cmd> {
        self.retouch.copied.clone().map_or_else(Vec::new, |copied| self.adjust(Adjust::All(copied)))
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::develop::Finish;

    use super::*;
    use crate::app::library::testing::library;
    use crate::app::library::viewer;

    fn viewing(names: &[&str]) -> Library {
        let mut library = library(names);
        library.view(viewer::Msg::Open(0));
        drop(library.retouch(Msg::Panel(true)));
        library
    }

    fn recipe(library: &Library, at: usize) -> Develop {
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
        drop(library.retouch(Msg::RedEye { point: (0.25, 0.5), shown: (400.0, 200.0) }));
        let spot = recipe(&library, 0).red_eye[0].parts();
        assert!((spot[0] - 0.25).abs() < 1e-3 && (spot[1] - 0.5).abs() < 1e-3);
        assert!((spot[2] - 0.03).abs() < 1e-3, "three percent of the shorter side");
        drop(library.retouch(Msg::SpotSize(40)));
        assert_eq!(library.retouch.spot, 10);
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
}
