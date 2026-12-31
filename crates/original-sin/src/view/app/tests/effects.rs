//! The curve, local adjustments, the effects and the healing and clone
//! brushes in the edit panel.

use eframe::egui::{self, Key};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::State;
use super::retouch::{editing_a, middle, press_in_view, recipe, slide};
use crate::app::library::retouch::Brush;

/// Brings the widget with this label into view and gives its place.
fn reach(harness: &mut Harness<'static, State>, label: &str) -> egui::Rect {
    harness.get_by_label(label).scroll_to_me();
    harness.run();
    harness.get_by_label(label).rect()
}

fn open(harness: &mut Harness<'static, State>, section: &str) {
    reach(harness, section);
    press_in_view(harness, section);
}

/// Moves a slider one step with the keyboard.
fn nudge(harness: &mut Harness<'static, State>, slider: &str, key: Key) {
    harness.get_by_role_and_label(Role::Slider, slider).focus();
    harness.run();
    harness.key_press(key);
    harness.run();
}

#[test]
fn effects_turn_on_from_their_sliders_and_boxes() {
    let mut harness = editing_a();
    open(&mut harness, "Effects");
    nudge(&mut harness, "Vignette", Key::ArrowLeft);
    nudge(&mut harness, "Film grain", Key::ArrowRight);
    nudge(&mut harness, "Glow", Key::ArrowRight);
    nudge(&mut harness, "Soft focus", Key::ArrowRight);
    let effects = recipe(&harness).effects;
    assert_eq!((effects.vignette, effects.grain, effects.glow, effects.soft_focus), (-1, 1, 1, 1));
    nudge(&mut harness, "Tint", Key::ArrowRight);
    nudge(&mut harness, "Tint colour", Key::ArrowRight);
    let tint = recipe(&harness).effects.tint.expect("tint");
    assert_eq!((tint.hue(), tint.strength()), (31, 1));
    reach(&mut harness, "Filtered black & white");
    press_in_view(&mut harness, "Filtered black & white");
    nudge(&mut harness, "Filter colour", Key::ArrowLeft);
    assert_eq!(recipe(&harness).effects.filter, Some(29));
}

#[test]
fn a_double_click_on_a_slider_puts_it_back_to_rest() {
    let mut harness = editing_a();
    for _ in 0..3 {
        nudge(&mut harness, "Exposure", Key::ArrowRight);
    }
    assert_eq!(recipe(&harness).exposure, 3);
    let slider = harness.get_by_role_and_label(Role::Slider, "Exposure").rect();
    let at = slider.left_center() + egui::vec2(12.0, 0.0);
    harness.ctx.options_mut(|options| options.input_options.max_double_click_delay = 2.0);
    harness.event(egui::Event::PointerMoved(at));
    for pressed in [true, false, true, false] {
        let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
        harness.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers });
    }
    harness.run();
    assert_eq!(recipe(&harness).exposure, 0);
}

#[test]
fn the_focal_brush_keeps_the_clicked_part_in_colour() {
    let mut harness = editing_a();
    open(&mut harness, "Effects");
    reach(&mut harness, "\u{1f3af} Focal black & white\u{2026}");
    press_in_view(&mut harness, "\u{1f3af} Focal black & white\u{2026}");
    assert_eq!(harness.state().app.library.retouch.brush, Some(Brush::Focal));
    let at = middle(&harness);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    let focal = recipe(&harness).effects.focal.expect("focal").parts();
    assert!((focal[2] - 0.25).abs() < 1e-3, "{focal:?}");
    nudge(&mut harness, "Focal size", Key::ArrowRight);
    assert!((recipe(&harness).effects.focal.expect("focal").parts()[2] - 0.26).abs() < 1e-3);
    reach(&mut harness, "Remove focal");
    press_in_view(&mut harness, "Remove focal");
    assert_eq!(recipe(&harness).effects.focal, None);
}

fn right_click(harness: &mut Harness<'static, State>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.run();
    for pressed in [true, false] {
        let (button, modifiers) = (egui::PointerButton::Secondary, egui::Modifiers::NONE);
        harness.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers });
        harness.run();
    }
}

#[test]
fn curve_points_are_dragged_in_and_clicked_away() {
    let mut harness = editing_a();
    open(&mut harness, "Curve");
    let button = reach(&mut harness, "Reset curve");
    let from = egui::pos2(button.left() + 40.0, button.top() - 40.0);
    slide(&mut harness, from, egui::vec2(0.0, -50.0));
    let points = recipe(&harness).curve.points().to_vec();
    assert!(matches!(points[..], [[input, output]] if output > input + 30), "{points:?}");
    let at = from + egui::vec2(0.0, -50.0);
    right_click(&mut harness, at);
    assert!(recipe(&harness).curve.is_straight(), "a right click takes the point away");
    slide(&mut harness, from, egui::vec2(10.0, 30.0));
    assert!(!recipe(&harness).curve.is_straight());
    press_in_view(&mut harness, "Reset curve");
    assert!(recipe(&harness).curve.is_straight());
}

/// A press and release where the photo is drawn.
fn click_photo(harness: &mut Harness<'static, State>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
}

#[test]
fn heal_and_clone_brushes_patch_the_photo() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "\u{271a} Heal\u{2026}");
    let at = middle(&harness);
    click_photo(&mut harness, at);
    assert_eq!(recipe(&harness).patches.len(), 1);
    press_in_view(&mut harness, "Undo last");
    click_photo(&mut harness, at);
    press_in_view(&mut harness, "Undo all patches (1)");
    assert_eq!(recipe(&harness).patches, Vec::<sin_catalog::develop::Patch>::new());
    press_in_view(&mut harness, "Done");
    press_in_view(&mut harness, "\u{2398} Clone\u{2026}");
    harness.get_by_label("Click the part of the photo to copy from.");
    click_photo(&mut harness, at);
    harness.get_by_label("Now click the spot to cover with it.");
    click_photo(&mut harness, at + egui::vec2(30.0, 0.0));
    let patches = recipe(&harness).patches;
    assert!(matches!(patches[..], [sin_catalog::develop::Patch { from: Some(_), .. }]));
}

#[test]
fn radial_areas_are_drawn_and_tuned() {
    let mut harness = editing_a();
    open(&mut harness, "Areas");
    reach(&mut harness, "\u{25ce} Radial\u{2026}");
    press_in_view(&mut harness, "\u{25ce} Radial\u{2026}");
    let at = middle(&harness);
    slide(&mut harness, at, egui::vec2(40.0, 0.0));
    assert_eq!(recipe(&harness).local.len(), 1);
    nudge(&mut harness, "Area light", Key::ArrowRight);
    nudge(&mut harness, "Area warmth", Key::ArrowLeft);
    let local = recipe(&harness).local[0];
    assert_eq!((local.exposure, local.warmth), (26, -1));
    reach(&mut harness, "Work outside the circle");
    press_in_view(&mut harness, "Work outside the circle");
    let area = recipe(&harness).local[0].area;
    assert!(matches!(area, sin_catalog::develop::Area::Radial { outside: true, .. }));
    reach(&mut harness, "Remove this adjustment");
    press_in_view(&mut harness, "Remove this adjustment");
    assert_eq!(recipe(&harness).local.len(), 0);
}

#[test]
fn graduated_areas_are_drawn_and_chosen_from_the_list() {
    let mut harness = editing_a();
    open(&mut harness, "Areas");
    reach(&mut harness, "\u{1f313} Graduated\u{2026}");
    press_in_view(&mut harness, "\u{1f313} Graduated\u{2026}");
    let at = middle(&harness);
    slide(&mut harness, at - egui::vec2(0.0, 60.0), egui::vec2(0.0, 50.0));
    assert_eq!(harness.state().app.library.retouch.chosen, Some(0));
    reach(&mut harness, "Graduated 1");
    press_in_view(&mut harness, "Graduated 1");
    assert_eq!(harness.state().app.library.retouch.chosen, None, "a second click hides it");
    let local = recipe(&harness).local;
    assert!(matches!(local[..], [sin_catalog::develop::Local { exposure: -30, .. }]));
}
