//! Changing which keys do what.

use super::commands::words;
use super::reach::strike;
use super::*;
use crate::view::reach::letters;

#[test]
fn a_command_is_given_other_keys_and_says_so_everywhere() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::F1]);
    press(&mut harness, "Change the keys\u{2026}");
    words(&mut harness, "pick");
    strike(&mut harness, &[Key::Enter, Key::X]);
    harness.get_by_label("Enter takes them from: Reject");
    strike(&mut harness, &[Key::Enter, Key::Escape, Key::Escape, Key::X]);
    assert!(!harness.state().app.keys);
    assert_eq!(a_meta(&harness).flag, Flag::Picked);
    strike(&mut harness, &[Key::P]);
    assert_eq!(a_meta(&harness).flag, Flag::Picked, "P does nothing now");
    let text = harness.state().app.keymap.to_text();
    assert_eq!(text, "Original Sin\nmark.pick\tX\nmark.reject\t");
}

#[test]
fn keys_like_lightroom_are_one_click_away() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::F1]);
    press(&mut harness, "Like Lightroom");
    strike(&mut harness, &[Key::F1, Key::D]);
    assert!(harness.state().app.library.retouch.open);
    strike(&mut harness, &[Key::G]);
    assert!(harness.state().app.library.viewer.is_none());
    strike(&mut harness, &[Key::Semicolon]);
    assert_ne!(letters(&harness.ctx).len(), 0);
}
