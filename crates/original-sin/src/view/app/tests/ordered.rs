//! Keys and clicks that come together in one frame, as when the window is
//! slow to draw: each does what it would have done alone, in order.

use super::lib::Library;
use super::*;

fn key(key: Key, pressed: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

/// Presses the keys, all of them within one frame.
fn together(harness: &mut Harness<'static, State>, keys: &[(Modifiers, Key)]) {
    let events =
        keys.iter().flat_map(|&(held, struck)| [true, false].map(|p| key(struck, p, held)));
    harness.input_mut().events.extend(events);
    harness.run_steps(keys.len() + 2);
}

const NONE: Modifiers = Modifiers::NONE;

/// Six photos, the first chosen.
fn six() -> Harness<'static, State> {
    let names = ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg", "f.jpg"];
    let mut app = app_of(names.map(|name| entry(name, "2024:03:01 10:00:00")).into());
    app.library.selected = app.library.shown.first().copied().into_iter().collect();
    app.library.focus = app.library.shown.first().copied();
    harness(app)
}

/// The places of the photos for which this holds.
fn places(harness: &Harness<'static, State>, is: impl Fn(&Library, usize) -> bool) -> Vec<usize> {
    let library = &harness.state().app.library;
    let photos = library.shown.iter().enumerate();
    photos.filter(|&(_, &at)| is(library, at)).map(|(place, _)| place).collect()
}

fn rejected(library: &Library, at: usize) -> bool {
    library.catalog.get(at).is_some_and(|photo| photo.meta.flag == Flag::Rejected)
}

fn favourite(library: &Library, at: usize) -> bool {
    library.catalog.get(at).is_some_and(|photo| photo.meta.favorite)
}

fn chosen(library: &Library, at: usize) -> bool {
    library.selected.contains(&at)
}

#[test]
fn a_mark_after_a_move_is_for_the_photo_moved_to() {
    let mut harness = six();
    together(&mut harness, &[(NONE, Key::ArrowRight), (NONE, Key::ArrowRight), (NONE, Key::X)]);
    assert_eq!(places(&harness, rejected), [2]);
    together(&mut harness, &[(Modifiers::SHIFT, Key::X), (Modifiers::SHIFT, Key::X)]);
    assert_eq!(places(&harness, rejected), [2, 3]);
    assert_eq!(places(&harness, chosen), [4], "gone on twice");
}

#[test]
fn a_mark_after_a_click_is_for_the_photo_clicked() {
    let mut harness = six();
    let pos = harness.get_by_role_and_label(Role::Button, "d.jpg").rect().center();
    let button = egui::PointerButton::Primary;
    let click = |pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: NONE };
    let events =
        [egui::Event::PointerMoved(pos), click(true), click(false), key(Key::X, true, NONE)];
    harness.input_mut().events.extend(events);
    harness.run();
    assert_eq!(places(&harness, rejected), places(&harness, chosen));
    assert_eq!(places(&harness, rejected).len(), 1);
}

#[test]
fn a_held_arrow_moves_once_for_each_time_it_comes() {
    let mut harness = six();
    harness.input_mut().events.extend([(); 3].map(|()| key(Key::ArrowRight, true, NONE)));
    harness.step();
    assert_eq!(places(&harness, chosen), [3]);
}

#[test]
fn runs_are_added_to_what_was_chosen_with_ctrl_and_shift() {
    let mut harness = six();
    let both = Modifiers::COMMAND | Modifiers::SHIFT;
    let ctrl = Modifiers::COMMAND;
    let away = [(ctrl, Key::ArrowRight), (ctrl, Key::ArrowRight), (ctrl, Key::ArrowRight)];
    together(&mut harness, &away);
    together(&mut harness, &[(NONE, Key::Space)]);
    together(&mut harness, &[(both, Key::ArrowRight)]);
    assert_eq!(places(&harness, chosen), [0, 3, 4]);
}

#[test]
fn favourite_goes_by_all_the_photos_it_is_for() {
    let mut harness = six();
    together(&mut harness, &[(NONE, Key::F)]);
    together(&mut harness, &[(Modifiers::SHIFT, Key::ArrowRight), (NONE, Key::ArrowRight)]);
    together(&mut harness, &[(Modifiers::COMMAND, Key::ArrowLeft), (NONE, Key::F)]);
    assert_eq!(places(&harness, favourite), [0, 2], "the one chosen, not the one in focus");
    together(&mut harness, &[(Modifiers::COMMAND, Key::A), (NONE, Key::F)]);
    assert_eq!(places(&harness, favourite), [0, 1, 2, 3, 4, 5]);
    together(&mut harness, &[(NONE, Key::F)]);
    assert_eq!(places(&harness, favourite), Vec::<usize>::new());
}
