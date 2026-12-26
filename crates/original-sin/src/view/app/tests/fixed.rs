//! Nothing moves: whatever is chosen, opened, typed or told, what is on
//! screen stays where it was.

use std::collections::BTreeMap;

use super::*;

/// Things of every bar and panel, which no use of the app may move.
const FIXED: [&str; 22] = [
    "Library",
    "Tools",
    "Undo",
    "Save search",
    "Clear search",
    "\u{2728} Describe",
    "\u{2630}",
    "\u{2b05} Back",
    "Info",
    "Edit",
    "Untagged   2",
    "Bursts   0",
    "Timeline",
    "Searches",
    "Choose none (Esc)",
    "\u{2665}",
    "\u{27f3}",
    "Add to album",
    "Tag",
    "Share",
    "Make",
    "\u{1f5d1}",
];

/// Where each of them is.
fn places(harness: &Harness<'static, State>, names: &[&'static str]) -> BTreeMap<String, String> {
    let place = |name: &&str| {
        let rect = harness.get_by_label(name).rect();
        ((*name).to_owned(), format!("{:.1} {:.1}", rect.min, rect.max))
    };
    names.iter().map(place).collect()
}

/// The library in a window as small as it goes, with nothing under way.
fn quiet() -> Harness<'static, State> {
    let mut app = idle_app();
    app.library.tasks.finish(Kind::Save);
    app.library.notice = None;
    let mut harness = harness(app);
    theme::apply(&harness.ctx);
    harness.set_size(egui::vec2(860.0, 560.0));
    harness.run();
    harness
}

#[test]
fn choosing_searching_working_and_telling_move_nothing() {
    let mut harness = quiet();
    let before = places(&harness, &FIXED);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    assert_eq!(places(&harness, &FIXED), before, "with photos chosen");
    harness.state_mut().app.library.tasks.start(Kind::Export, 3);
    harness.state_mut().app.library.tasks.start(Kind::Save, 3);
    harness.state_mut().app.library.notice = Some("Something worth saying ".repeat(20));
    harness.run();
    assert_eq!(places(&harness, &FIXED), before, "with work under way and a notice");
    harness.key_press(Key::Slash);
    harness.run();
    harness.event(egui::Event::Text("nothing like it".into()));
    harness.run();
    assert_eq!(places(&harness, &FIXED), before, "with a search that finds nothing");
}

#[test]
fn opening_a_photo_and_editing_it_move_nothing() {
    let mut harness = quiet();
    let before = places(&harness, &FIXED);
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().app.library.viewer.is_some());
    assert_eq!(places(&harness, &FIXED), before, "with a photo open");
    press(&mut harness, "Edit");
    assert!(harness.state().app.library.retouch.open);
    assert_eq!(places(&harness, &FIXED), before, "while editing it");
}

#[test]
fn the_details_stay_put_from_photo_to_photo() {
    let mut harness = focused_on_a();
    let tabs = ["Found", "Camera", "Place", "Rights"];
    let before = places(&harness, &tabs);
    harness.get_by_role_and_label(Role::Button, "c.mp4").click();
    harness.run();
    assert_eq!(places(&harness, &tabs), before, "on a photo with nothing said of it");
}

#[test]
fn a_long_detail_takes_more_lines_and_no_more_width() {
    let mut harness = focused_on_a();
    let photo = |harness: &Harness<'static, State>| {
        harness.get_by_role_and_label(Role::Button, "c.mp4").rect()
    };
    harness.get_by_label("Camera").click();
    harness.run();
    let before = photo(&harness);
    let long = ["IMG_20260507_141058.jpg"; 3].join(", ");
    tell_details(&mut harness, ("Made from", &long), None);
    harness.run_steps(3);
    assert_eq!(photo(&harness), before, "the photos keep their room");
    let shown = harness.get_by_label(&long).rect();
    let window = harness.ctx.content_rect();
    assert!(window.contains_rect(shown) && shown.height() > 24.0, "{shown:?} in {window:?}");
}

#[test]
fn taking_up_a_tool_moves_no_slider() {
    let mut harness = retouch::editing_a();
    let sliders = ["Hold to see the original", "Auto contrast", "\u{2728} I'm feeling lucky"];
    let before = places(&harness, &sliders);
    for tool in ["\u{2702} Crop\u{2026}", "\u{1f441} Red-eye\u{2026}", "\u{2398} Clone\u{2026}"] {
        press(&mut harness, tool);
        assert_eq!(places(&harness, &sliders), before, "with {tool} in hand");
    }
}

#[test]
fn typing_a_search_while_a_photo_is_open_goes_back_to_the_grid() {
    let mut harness = quiet();
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Slash);
    harness.run();
    harness.event(egui::Event::Text("a".into()));
    harness.run();
    let library = &harness.state().app.library;
    assert!(library.viewer.is_none() && library.query == "a");
}
