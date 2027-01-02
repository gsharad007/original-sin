//! What an import would bring, looked through and settled by keys.

use super::*;

/// Two photos to import into an empty library or, `alike`, taken in the
/// same moment as one that is there.
fn compared(alike: bool) -> Harness<'static, State> {
    compared_of(2, alike)
}

/// So many photos to import, called by their numbers.
fn compared_of(count: u8, alike: bool) -> Harness<'static, State> {
    use merge::{Msg as Merge, ScanEnd, Side};
    use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};
    let facts = |path: &str, label: u8| {
        let hash = ContentHash::from_bytes([label; 32]);
        let local = LocalSecond::parse_exif("2024:03:15 10:20:30");
        Facts { local, ..Facts::bare(path.into(), MediaKind::Photo, hash) }
    };
    let library: Vec<Facts> = alike.then(|| facts("lib/a.jpg", 255)).into_iter().collect();
    let takeout: Vec<Facts> = (0..count).map(|n| facts(&format!("t/{n}.jpg"), n)).collect();
    let judgements = sin_core::judge(&library, &takeout);
    let scan = sin_engine::Scan {
        library,
        takeout,
        judgements,
        unreadable: vec![],
        keepsakes: sin_core::Keepsakes::default(),
        reuse: sin_engine::Reuse::default(),
        unkept: None,
    };
    let mut app = App { tab: Tab::Import, ..App::default() };
    let picked = [(Side::Library, "/photos"), (Side::Takeout, "/takeout")];
    let picked = picked.map(|(side, path)| Merge::Picked(side, path.into()));
    let ended = Merge::ScanEnded(ScanEnd::Done(Box::new(scan)));
    for msg in picked.into_iter().chain([Merge::StartScan, ended]) {
        drop(app.step(msg.into()));
    }
    harness(app)
}

#[test]
fn enter_goes_through_an_import_and_a_copy_is_still_asked_about() {
    let mut harness = compared(false);
    let copies = |harness: &Harness<'static, State>| {
        asked_for(harness, |c| matches!(c, crate::app::Cmd::Merge(merge::Cmd::Absolve { .. })))
    };
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Yes, copy");
    assert!(!copies(&harness), "only asked");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert!(copies(&harness));
}

#[test]
fn everything_found_by_an_import_has_letters() {
    for alike in [false, true] {
        reach::all_lettered(&mut compared(alike), "in what was found");
    }
    let mut asking = compared(false);
    let ask = |harness: &mut Harness<'static, State>| reach::strike(harness, &[Key::Enter]);
    reach::lettered_over(&mut asking, ask, "when asked to copy");
}

#[test]
fn the_photos_in_doubt_are_settled_by_keys() {
    let mut harness = compared(true);
    let undecided = |harness: &Harness<'static, State>| match &harness.state().app.merge.screen {
        crate::model::Screen::Findings(findings) => Some(findings.tally.undecided),
        _ => None,
    };
    harness.get_by_label("for you to decide").click();
    harness.run_steps(3);
    assert_eq!(undecided(&harness), Some(2));
    harness.get_by_label("Keep my original (K)");
    harness.key_press(Key::K);
    harness.run_steps(3);
    assert_eq!(undecided(&harness), Some(1));
    harness.key_press(Key::I);
    harness.run_steps(3);
    assert_eq!(undecided(&harness), Some(0));
}

fn list_of<'a>(harness: &'a Harness<'static, State>) -> &'a merge::Findings {
    let merge::Screen::Findings(findings) = &harness.state().app.merge.screen else {
        panic!("looking at what was found")
    };
    findings
}

#[test]
fn the_keys_pick_files_to_import_and_leave_them_out() {
    let mut harness = compared(false);
    let press = |harness: &mut Harness<'static, State>, key| {
        harness.key_press(key);
        harness.run();
    };
    press(&mut harness, Key::N);
    press(&mut harness, Key::N);
    assert_eq!(list_of(&harness).selected, Some("t/1.jpg".into()));
    press(&mut harness, Key::P);
    press(&mut harness, Key::K);
    assert_eq!(list_of(&harness).tally.left_out, 1);
    assert_eq!(list_of(&harness).selected, Some("t/1.jpg".into()), "on to the next");
    press(&mut harness, Key::P);
    press(&mut harness, Key::I);
    assert_eq!(list_of(&harness).tally.copies, 2);
}

#[test]
fn letters_typed_to_search_an_import_choose_nothing() {
    let mut harness = compared(false);
    let find = |harness: &mut Harness<'static, State>| {
        let fields = harness.get_all_by_role(egui::accesskit::Role::TextInput);
        fields.last().map(|field| field.click()).expect("a field");
        harness.run();
    };
    find(&mut harness);
    let typed = egui::Event::Text("kik".into());
    harness.event(typed);
    harness.key_press(Key::K);
    harness.run();
    assert!(list_of(&harness).narrow.starts_with("kik"), "typed");
    assert_eq!(list_of(&harness).tally.left_out, 0);
    assert_eq!(list_of(&harness).visible.len(), 0);
}

#[test]
fn nothing_moves_when_a_count_is_picked() {
    let mut harness = compared(true);
    let places = |harness: &Harness<'static, State>| {
        ["for you to decide", "already in your library"].map(|at| harness.get_by_label(at).rect())
    };
    let before = places(&harness);
    harness.get_by_label("for you to decide").click();
    harness.run_steps(3);
    assert_eq!(places(&harness), before);
}

/// So many photos in doubt, looked through one by one.
fn doubting(count: u8) -> Harness<'static, State> {
    let mut harness = compared_of(count, true);
    harness.get_by_label("for you to decide").click();
    harness.run_steps(3);
    harness
}

#[test]
fn the_keys_go_from_one_photo_in_doubt_to_another() {
    let mut harness = doubting(3);
    let mut after = |key| {
        harness.key_press(key);
        harness.run_steps(3);
        list_of(&harness).selected.clone()
    };
    assert_eq!(after(Key::K), Some("t/1.jpg".into()));
    assert_eq!(after(Key::P), Some("t/0.jpg".into()), "back to change the answer");
    assert_eq!(after(Key::N), Some("t/1.jpg".into()));
    assert_eq!([after(Key::K), after(Key::K)], [Some("t/2.jpg".into()), None]);
    assert_eq!(after(Key::N), Some("t/0.jpg".into()), "with none left to decide too");
}

#[test]
fn the_list_beside_a_photo_in_doubt_follows_it() {
    let mut harness = doubting(60);
    let shown = |harness: &Harness<'static, State>, name: &str| {
        let window = harness.ctx.content_rect();
        harness.query_all_by_label(name).any(|row| window.contains_rect(row.rect()))
    };
    assert!(shown(&harness, "0.jpg") && !shown(&harness, "45.jpg"));
    for _ in 0..45 {
        harness.key_press(Key::K);
        harness.run_steps(2);
    }
    harness.run_steps(8);
    assert_eq!(list_of(&harness).selected, Some("t/45.jpg".into()));
    assert!(shown(&harness, "45.jpg") && !shown(&harness, "0.jpg"));
    let lit = marked(&harness, Role::Button);
    assert!(lit.contains(&"45.jpg".into()) && !lit.contains(&"44.jpg".into()), "{lit:?}");
}
