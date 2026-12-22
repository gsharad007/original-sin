//! Editing by keys: sliders gone through and slid, and tools moved over the
//! photo.

use sin_catalog::develop::Develop;

use super::reach::strike;
use super::*;
use crate::app::library::Kit;
use crate::view::reach::letters_at;

fn recipe(harness: &Harness<'static, State>) -> Develop {
    a_meta(harness).develop
}

#[test]
fn sliders_are_gone_through_and_slid_as_one_step_to_undo() {
    let mut harness = retouch::editing_a();
    strike(&mut harness, &[Key::ArrowDown]);
    strike(&mut harness, &[Key::ArrowDown]);
    for _ in 0..5 {
        harness.key_down(Key::ArrowRight);
        harness.step();
    }
    harness.key_up(Key::ArrowRight);
    harness.run();
    assert_eq!(recipe(&harness).exposure, 5);
    strike(&mut harness, &[Key::Num2]);
    assert_eq!(a_meta(&harness).rating.stars(), 2, "letters and numbers work as ever");
    for _ in 0..2 {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        harness.run();
    }
    assert_eq!(recipe(&harness).exposure, 0, "in one step");
    strike(&mut harness, &[Key::Escape]);
    assert!(harness.state().app.library.viewer.is_some(), "Esc left the slider only");
    strike(&mut harness, &[Key::CloseBracket]);
    assert_eq!(harness.state().app.library.looks.kit, Kit::Colour);
}

#[test]
fn holding_o_shows_the_original() {
    let mut harness = retouch::editing_a();
    press(&mut harness, "Auto contrast");
    harness.key_down(Key::O);
    harness.run();
    assert!(harness.state().app.library.retouch.original);
    harness.key_up(Key::O);
    harness.run();
    assert!(!harness.state().app.library.retouch.original);
}

#[test]
fn tools_work_on_the_photo_with_the_arrows_and_space() {
    let mut harness = retouch::editing_a();
    let far = |harness: &mut Harness<'static, State>, key| {
        harness.key_press_modifiers(Modifiers::SHIFT, key);
        harness.run();
    };
    press(&mut harness, "\u{271a} Heal\u{2026}");
    far(&mut harness, Key::ArrowLeft);
    strike(&mut harness, &[Key::ArrowDown, Key::Space]);
    let patches = recipe(&harness).patches;
    let [x, y, _] = patches.first().expect("healed").spot.parts();
    assert!(x < 0.45 && y > 0.5, "{x} {y}");
    press(&mut harness, "\u{2702} Crop\u{2026}");
    for key in [Key::ArrowLeft, Key::ArrowUp] {
        (0..10).for_each(|_| far(&mut harness, key));
    }
    strike(&mut harness, &[Key::Space]);
    far(&mut harness, Key::ArrowRight);
    far(&mut harness, Key::ArrowDown);
    strike(&mut harness, &[Key::Space, Key::Enter]);
    let [left, top, right, bottom] = recipe(&harness).crop.expect("cropped").edges();
    assert!(left > 0.05 && top > 0.05 && right > 0.99 && bottom > 0.99, "{left} {top}");
}

#[test]
fn the_curve_is_bent_with_the_arrows_once_gone_to() {
    let mut harness = retouch::editing_a();
    press(&mut harness, "Curve");
    strike(&mut harness, &[Key::G]);
    let at = harness.get_by_label("Reset curve").rect().center() - egui::vec2(0.0, 60.0);
    let name = letters_at(&harness.ctx, at).expect("the curve");
    let keys: Vec<Key> =
        name.to_uppercase().chars().filter_map(|c| Key::from_name(&c.to_string())).collect();
    strike(&mut harness, &keys);
    strike(&mut harness, &[Key::Space]);
    for _ in 0..12 {
        strike(&mut harness, &[Key::ArrowUp]);
    }
    strike(&mut harness, &[Key::Space]);
    assert!(!recipe(&harness).curve.is_straight());
    strike(&mut harness, &[Key::Escape, Key::ArrowLeft]);
    assert_ne!(harness.state().app.library.viewer.as_ref().map(|v| v.at), Some(0));
}
