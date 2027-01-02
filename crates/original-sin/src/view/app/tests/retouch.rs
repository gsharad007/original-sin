//! The edit panel, the crop box and the red-eye brush in the viewer.

use eframe::egui::{self, Key};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::develop::{Crop, Develop, Finish, Part};

use super::{State, a_meta, asked_for, harness, hover_tool, library_app};
use crate::app::Cmd;
use crate::app::library::retouch::Brush;
use crate::app::library::{self as lib, Cmd as LibraryCmd};
use crate::gallery::{Key as Picture, Look};

/// The first photo open in the viewer, with a 400 x 300 picture loaded.
pub(super) fn editing_a() -> Harness<'static, State> {
    let mut app = library_app();
    let a = app.library.catalog.entries().iter().position(|e| e.name() == "a.jpg");
    drop(app.step(lib::viewer::Msg::Open(a.expect("a")).into()));
    let mut harness = harness(app);
    let entry = harness.state().app.library.catalog.get(a.expect("a")).expect("entry").clone();
    let image = egui::ColorImage::filled([400, 300], egui::Color32::GRAY);
    let texture = harness.ctx.load_texture("a", image, egui::TextureOptions::LINEAR);
    harness.state_mut().gallery.insert(Picture::Full(Look::of(&entry), 400), texture);
    harness.key_press(Key::E);
    harness.run();
    harness
}

/// Click the widget with this label, scrolled into view, and let the
/// frame settle.
pub(super) fn press_in_view(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).scroll_to_me();
    harness.run();
    harness.get_by_label(label).click();
    harness.run();
}

/// Drag the pointer from `from` by `by` in a few steps, as a hand would.
pub(super) fn slide(harness: &mut Harness<'static, State>, from: egui::Pos2, by: egui::Vec2) {
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    for step in [0.25, 0.5, 0.75, 1.0] {
        harness.hover_at(from + by * step);
        harness.run();
    }
    harness.drop_at(from + by);
    harness.run();
}

pub(super) fn recipe(harness: &Harness<'static, State>) -> Develop {
    a_meta(harness).develop
}

/// The middle of the viewer, where the picture is drawn.
pub(super) fn middle(harness: &Harness<'static, State>) -> egui::Pos2 {
    let row = harness.get_by_label("Info").rect().max.y;
    let bar = harness.get_by_label("Choose none (Esc)").rect().min.y;
    egui::pos2(606.0, f32::midpoint(row, bar - 66.0))
}

#[test]
fn one_click_fixes_finishes_and_moving_edits() {
    let mut harness = editing_a();
    assert!(harness.state().app.library.retouch.open);
    press_in_view(&mut harness, "\u{2728} I'm feeling lucky");
    assert!(recipe(&harness).auto_contrast && recipe(&harness).auto_colour);
    for label in ["Colour", "Sepia", "Copy edits", "Reset all"] {
        press_in_view(&mut harness, label);
    }
    assert!(recipe(&harness).is_untouched());
    press_in_view(&mut harness, "Paste edits");
    assert_eq!(recipe(&harness).finish, Finish::Sepia);
    press_in_view(&mut harness, "Fix");
    press_in_view(&mut harness, "Auto colour");
    assert!(!recipe(&harness).auto_colour);
    press_in_view(&mut harness, "Info");
    assert!(!harness.state().app.library.retouch.open);
}

#[test]
fn sliders_save_what_the_keys_set() {
    let mut harness = editing_a();
    harness.get_by_role_and_label(Role::Slider, "Exposure").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(recipe(&harness).exposure, 1);
    harness.get_by_role_and_label(Role::Slider, "Straighten \u{b0}").focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(recipe(&harness).straighten, -1);
}

#[test]
fn holding_the_button_shows_the_original() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Colour");
    press_in_view(&mut harness, "Black & white");
    harness.state_mut().app.library.card = Some("A card".into());
    harness.run();
    let button = harness.get_by_label("Hold to see the original").rect().center();
    harness.hover_at(button);
    harness.drag_at(button);
    harness.run();
    assert!(harness.state().app.library.retouch.original);
    harness.drop_at(button);
    harness.run();
    harness.run();
    assert!(!harness.state().app.library.retouch.original);
}

#[test]
fn the_crop_box_moves_with_the_pointer_and_enter_applies_it() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "\u{2702} Crop\u{2026}");
    assert_eq!(harness.state().app.library.retouch.brush, Some(Brush::Crop));
    let start = Crop::new(0.25, 0.25, 0.75, 0.75).expect("crop");
    drop(harness.state_mut().app.step(lib::retouch::Msg::DrawCrop(start).into()));
    harness.run();
    let from = middle(&harness);
    slide(&mut harness, from, egui::vec2(40.0, 0.0));
    let moved = harness.state().app.library.retouch.crop.expect("crop").edges();
    assert!((moved[0] - 0.35).abs() < 0.02, "moved a tenth across: {moved:?}");
    harness.key_press(Key::Enter);
    harness.run();
    let saved = recipe(&harness).crop.expect("saved").edges();
    assert!((saved[0] - 0.35).abs() < 0.02 && harness.state().app.library.retouch.brush.is_none());
}

#[test]
fn the_crop_shape_is_chosen_and_a_crop_can_be_removed() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "\u{2702} Crop\u{2026}");
    harness.get_by_role(Role::ComboBox).click();
    harness.run();
    press_in_view(&mut harness, "Square");
    assert_eq!(harness.state().app.library.retouch.aspect, lib::retouch::Aspect::Square);
    press_in_view(&mut harness, "Cancel");
    let mut meta = a_meta(&harness);
    meta.develop.crop = Crop::new(0.1, 0.1, 0.9, 0.9);
    let at = harness.state().app.library.focus.expect("focus");
    drop(harness.state_mut().app.library.catalog.replace_meta(at, meta));
    harness.run();
    press_in_view(&mut harness, "Remove crop");
    assert_eq!(recipe(&harness).crop, None);
}

/// How many times red eyes were looked for.
fn looks(harness: &Harness<'static, State>) -> usize {
    let sent = &harness.state().sent;
    sent.iter().filter(|c| matches!(c, Cmd::Library(LibraryCmd::FindRedEyes { .. }))).count()
}

#[test]
fn red_eye_clicks_add_fixes_until_done() {
    let mut harness = editing_a();
    harness.get_by_label("\u{1f441} Red-eye\u{2026}").click();
    harness.run();
    assert_eq!(looks(&harness), 1, "taking up the brush looks for red eyes");
    press_in_view(&mut harness, "Find red eyes");
    assert_eq!(looks(&harness), 2);
    let at = middle(&harness);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    assert_eq!(recipe(&harness).red_eye.len(), 1);
    harness.get_by_label("Undo all (1)").click();
    harness.run();
    assert_eq!(recipe(&harness).red_eye, Vec::<sin_catalog::develop::Spot>::new());
    harness.key_press(Key::Escape);
    harness.run();
    let library = &harness.state().app.library;
    assert!(library.retouch.brush.is_none() && library.viewer.is_some(), "Esc drops the brush");
}

/// Nudge the slider with this label one step with this key.
fn nudge(harness: &mut Harness<'static, State>, label: &str, key: Key) {
    harness.get_by_role_and_label(Role::Slider, label).focus();
    harness.run();
    harness.key_press(key);
    harness.run();
}

#[test]
fn the_detail_lens_and_hue_sliders_save_what_the_keys_set() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Detail");
    nudge(&mut harness, "Noise reduction", Key::ArrowRight);
    nudge(&mut harness, "Clarity", Key::ArrowLeft);
    nudge(&mut harness, "Dehaze", Key::ArrowRight);
    press_in_view(&mut harness, "Lens");
    nudge(&mut harness, "Upright", Key::ArrowRight);
    nudge(&mut harness, "Red fringe", Key::ArrowLeft);
    let done = recipe(&harness);
    assert_eq!((done.noise, done.clarity, done.dehaze), (1, -1, 1));
    assert_eq!((done.optics.vertical, done.optics.red_fringe), (1, -1));
    press_in_view(&mut harness, "Hues");
    let blues = harness.get_all_by_role_and_label(Role::Slider, "Blue");
    blues.into_iter().nth(1).expect("its saturation").focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(recipe(&harness).bands.get(5, Part::Saturation), -1);
    press_in_view(&mut harness, "Reset hues");
    assert!(recipe(&harness).bands.is_none());
}

#[test]
fn a_lens_profile_is_asked_for_and_can_be_taken_off() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Lens");
    press_in_view(&mut harness, "Use lens profile");
    let asked = asked_for(
        &harness,
        |c| matches!(c, Cmd::Library(LibraryCmd::FindLensProfiles { photos, .. }) if photos.len() == 1),
    );
    assert!(asked, "the photo shown is looked up");
    let profile = sin_catalog::develop::Profile::read("poly3 -0.02;-;-;1 1.5").expect("profile");
    let found = sin_catalog::lenses::Found { lens: "Lens A".to_owned(), profile };
    let msg = lib::retouch::Msg::LensProfiles(vec![(("a.jpg".into(), 0), Ok(found))]);
    drop(harness.state_mut().app.step(msg.into()));
    harness.run();
    assert!(recipe(&harness).optics.profile.is_some());
    press_in_view(&mut harness, "Remove profile");
    assert_eq!(recipe(&harness).optics.profile, None);
}

/// A click in the middle of the photo.
fn click_middle(harness: &mut Harness<'static, State>) {
    let at = middle(harness);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
}

/// The photo and point whose colour the app asked the shell for.
fn sample_asked(harness: &Harness<'static, State>) -> Option<(std::path::PathBuf, (f64, f64))> {
    harness.state().sent.iter().find_map(|command| match command {
        crate::app::Cmd::Library(lib::Cmd::Sample { path, point, .. }) => {
            Some((path.clone(), *point))
        }
        _ => None,
    })
}

#[test]
fn white_balance_is_picked_with_one_click_on_the_photo() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Colour");
    press_in_view(&mut harness, "Pick white balance\u{2026}");
    assert_eq!(harness.state().app.library.retouch.brush, Some(Brush::Neutral));
    harness.get_by_label("Click a part that should be grey or white.");
    click_middle(&mut harness);
    assert!(harness.state().app.library.retouch.brush.is_none(), "one pick, then put down");
    let (path, point) = sample_asked(&harness).expect("the colour is asked for");
    assert!(path.ends_with("a.jpg") && (0.0..=1.0).contains(&point.0), "{point:?}");
    let sampled = lib::retouch::Msg::Sampled { path, colour: Some([90.0; 3]) };
    drop(harness.state_mut().app.step(lib::Msg::from(sampled).into()));
    harness.run();
    assert!(recipe(&harness).neutral.is_some());
    press_in_view(&mut harness, "Reset white balance");
    assert!(recipe(&harness).neutral.is_none());
}

/// Types `text` into the last text field, which is the panel's.
fn type_in(harness: &mut Harness<'static, State>, text: &str) {
    harness.get_all_by_role(Role::TextInput).last().expect("the field").click();
    harness.run();
    harness.get_all_by_role(Role::TextInput).last().expect("the field").type_text(text);
    harness.run();
}

#[test]
fn a_look_is_kept_as_a_preset_and_given_from_the_panel() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Colour");
    press_in_view(&mut harness, "Sepia");
    press_in_view(&mut harness, "Presets");
    harness.get_by_label("No presets yet.");
    type_in(&mut harness, "Old photo");
    press_in_view(&mut harness, "Save as preset");
    let presets = &harness.state().app.library.retouch.presets;
    assert_eq!((presets.len(), presets[0].name.as_str()), (1, "Old photo"));
    press_in_view(&mut harness, "Reset all");
    assert!(recipe(&harness).is_untouched());
    press_in_view(&mut harness, "Old photo");
    assert_eq!(recipe(&harness).finish, Finish::Sepia);
    press_in_view(&mut harness, "Forget Old photo");
    assert_eq!(harness.state().app.library.retouch.presets, []);
    press_in_view(&mut harness, "Bring back \u{201c}Old photo\u{201d}");
    assert_eq!(harness.state().app.library.retouch.presets.len(), 1);
}

#[test]
fn the_grid_menu_gives_a_preset_to_the_chosen_photos() {
    let mut harness = super::focused_on_a();
    let look = Develop { finish: Finish::BlackWhite, ..Develop::default() };
    let preset = sin_catalog::develop::Preset { name: "Mono".into(), look };
    harness.state_mut().app.library.retouch.presets.push(preset);
    harness.get_by_role_and_label(Role::Button, "a.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Edits").hover();
    harness.run();
    harness.get_by_label("Apply preset").hover();
    harness.run();
    harness.get_by_label("Mono").click();
    harness.run();
    assert_eq!(recipe(&harness).finish, Finish::BlackWhite);
}

#[test]
fn the_grid_menu_fixes_the_chosen_photos_and_sets_the_watermark() {
    let mut harness = super::focused_on_a();
    harness.get_by_role_and_label(Role::Button, "a.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Edits").hover();
    harness.run();
    press_in_view(&mut harness, "Black & white");
    harness.run();
    assert_eq!(recipe(&harness).finish, Finish::BlackWhite);
    hover_tool(&mut harness, "Export settings");
    harness.get_by_label("Top left").click();
    harness.run();
    let corner = harness.state().app.library.corner;
    assert_eq!(corner, sin_output::watermark::Corner::TopLeft);
}

#[test]
fn the_photo_pans_and_zooms_with_the_pointer() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Info");
    let from = middle(&harness);
    press_in_view(&mut harness, "100%");
    slide(&mut harness, from, egui::vec2(30.0, 10.0));
    let viewer = |harness: &Harness<'static, State>| harness.state().app.library.viewer.clone();
    assert_ne!(viewer(&harness).map(|v| v.pan), Some((0.0, 0.0)));
    harness.hover_at(from);
    let (delta, modifiers) = (egui::vec2(0.0, 300.0), egui::Modifiers::NONE);
    let (phase, source) = (egui::TouchPhase::Move, egui::MouseWheelSource::Wheel);
    let unit = egui::MouseWheelUnit::Point;
    harness.event(egui::Event::MouseWheel { unit, delta, modifiers, phase, source });
    harness.run_steps(10);
    let zoom = viewer(&harness).map(|v| v.zoom);
    assert_ne!(zoom, Some(lib::viewer::Zoom::Scale(1.0)), "the wheel zooms");
}

#[test]
fn the_original_shows_while_a_key_with_ctrl_is_held() {
    let mut harness = editing_a();
    press_in_view(&mut harness, "Colour");
    press_in_view(&mut harness, "Black & white");
    let keys = "Original Sin\nhand.original\tCtrl+J";
    harness.state_mut().app.keymap = crate::app::keymap::Keymap::from_text(keys);
    for (modifiers, held) in [(egui::Modifiers::COMMAND, true), (egui::Modifiers::NONE, false)] {
        harness.event(egui::Event::ModifiersChanged(modifiers));
        harness.key_down(Key::J);
        harness.run();
        assert_eq!(harness.state().app.library.retouch.original, held);
        harness.key_up(Key::J);
        harness.run();
        assert!(!harness.state().app.library.retouch.original);
    }
}
