//! The viewer: stepping, zooming and comparing photos.

use super::*;

#[test]
fn the_viewer_compares_up_to_four_photos() {
    let mut app = library_app();
    app.library.selected = app.library.shown.iter().copied().collect();
    let first = app.library.shown[0];
    drop(app.step(lib::viewer::Msg::Open(first).into()));
    let mut harness = harness(app);
    harness.get_by_label("Compare").click();
    harness.run();
    let compared = harness.state().app.library.viewer.as_ref().map(|v| v.compare.len());
    assert_eq!(compared, Some(2));
}

#[test]
fn each_photo_compared_has_its_own_place() {
    let mut app = library_app();
    let [first, second] = ["a.jpg", "b.jpg"].map(|name| app.library.catalog.find(name.as_ref()));
    let compare = second.into_iter().collect();
    app.library.viewer = first.map(|at| Viewer { compare, ..Viewer::new(at) });
    let words = drawn::words(&harness(app));
    assert_eq!(words.iter().filter(|(word, _)| word == "\u{2026}").count(), 2, "{words:?}");
}

#[test]
fn the_heading_is_one_row_within_the_window() {
    let mut harness = focused_on_a();
    for _ in 0..5 {
        harness.run();
    }
    let row = ["\u{2630}", "\u{2728} Highlights", "Edit"];
    for control in row {
        assert!(harness.get_by_label(control).rect().max.x <= 1280.0, "{control} is hidden");
    }
    let rows = row.map(|control| harness.get_by_label(control).rect().center().y);
    assert!((rows[0] - rows[1]).abs() < 4.0, "the toolbar is one row: {rows:?}");
}

#[test]
fn the_viewer_steps_zooms_and_compares() {
    let mut app = library_app();
    let first = app.library.shown[0];
    app.library.viewer = Some(Viewer::new(first));
    let mut harness = harness(app);
    harness.get_by_label("Compare").click();
    harness.run();
    harness.get_by_label("100%").click();
    harness.run();
    harness.key_press(Key::Plus);
    harness.key_press(Key::Space);
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(harness.state().app.library.viewer.as_ref().is_some_and(|v| v.slideshow.is_some()));
    harness.get_by_label("\u{2b05} Back").click();
    harness.run();
    assert!(harness.state().app.library.viewer.is_none());
}
