use sin_catalog::develop::{Area, Effect, Finish, Patch};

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
