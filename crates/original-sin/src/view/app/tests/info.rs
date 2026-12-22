//! The info panel: judging, filing and placing a photo.

use super::*;

#[test]
fn the_info_panel_judges_the_photo() {
    let mut harness = focused_on_a();
    // WHY: in this order no hovered button's tooltip covers the next button
    for control in
        ["Ada  \u{2716}", "Clear place", "\u{2716} Reject", "\u{27f3}", "\u{2665}", "\u{2605}"]
    {
        harness.get_all_by_label(control).next().expect(control).click();
        harness.run();
    }
    let meta = a_meta(&harness);
    assert!(!meta.favorite && meta.flag == Flag::Rejected && meta.place.is_none(), "{meta:?}");
    assert_eq!(meta.people, Vec::<sin_catalog::Face>::new());
    assert_ne!(meta.rating.stars(), 4);
    harness.get_all_by_label("\u{25a0}").next().expect("label").click();
    harness.run();
    assert_ne!(a_meta(&harness).label, Some(Label::Green));
}

#[test]
fn the_info_panel_files_and_places_the_photo() {
    let mut harness = focused_on_a();
    let controls =
        ["Places/France  \u{2716}", "Trip  \u{2716}", "+ Trip", "Type coordinates", "Set place"];
    for control in controls.into_iter().chain(["Geotag from track"]) {
        harness.get_by_label(control).click();
        harness.run();
    }
    assert!(a_meta(&harness).tags.is_empty());
    press(&mut harness, "View");
    press(&mut harness, "Newest or highest first");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().app.library.sort.descending);
    harness.state_mut().app.library.query = "a".into();
    harness.run();
    harness.get_by_label("Save search").click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
}
