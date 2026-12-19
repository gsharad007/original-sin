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
fn the_toolbar_fits_beside_the_info_panel() {
    let mut harness = focused_on_a();
    for _ in 0..5 {
        harness.run();
    }
    let edge = harness.get_all_by_label("Resize panel").map(|n| n.rect().min.x).fold(0.0, f32::max);
    assert!(edge > 800.0, "the info panel grew to start at {edge}");
    for control in ["Tools", "Save search", "\u{2b07}"] {
        assert!(harness.get_by_label(control).rect().max.x <= edge, "{control} is hidden");
    }
    for role in [Role::ComboBox, Role::Slider] {
        assert!(harness.get_by_role(role).rect().max.x <= edge, "{role:?} is hidden");
    }
    let rows = ["Tools", "\u{2b07}"].map(|control| harness.get_by_label(control).rect().center().y);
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
    harness.key_press(Key::ArrowRight);
    harness.key_press(Key::Space);
    harness.run();
    assert!(harness.state().app.library.viewer.as_ref().is_some_and(|v| v.slideshow.is_some()));
    harness.get_by_label("\u{2b05} Back").click();
    harness.run();
    assert!(harness.state().app.library.viewer.is_none());
}
