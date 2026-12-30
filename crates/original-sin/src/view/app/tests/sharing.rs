//! What is shared and changed is what is chosen, and it is said before it
//! is done.

use super::*;

/// The photos shown once those of these names are chosen.
fn with_chosen(names: &[&str]) -> Harness<'static, State> {
    let mut app = idle_app();
    let library = &mut app.library;
    let found = names.iter().filter_map(|name| library.catalog.find(std::path::Path::new(name)));
    library.selected = found.collect();
    library.focus = library.selected.first().copied();
    harness(app)
}

#[test]
fn every_share_menu_says_what_copies_are_made_of_and_how() {
    let mut harness = with_chosen(&["a.jpg", "b.jpg"]);
    press(&mut harness, "Share");
    let made = "photos as JPEG, at most 2048 pixels wide or high, no watermark.";
    harness.get_by_label(&format!("Copies: 2 {made}"));
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "c.mp4").click_secondary();
    harness.run();
    harness.get_all_by_label("Share").last().expect("in the menu").click();
    harness.run();
    let left_out = "Videos left out: 1. To include them, choose \u{201c}Original file\u{201d} \
                    under Share, Export settings.";
    harness.get_by_label(&format!("Copies: 0 {made} {left_out}"));
    harness.get_all_by_label("Export settings").next().expect("one step away").click();
    harness.run();
    press(&mut harness, "Original file (no edits)");
    harness.get_by_label("Copies: 1 file as it is, without edits.");
}

#[test]
fn the_panel_says_that_changes_go_to_all_that_are_chosen() {
    let mut harness = with_chosen(&["a.jpg"]);
    let said = |count: usize| format!("{count} chosen: changes go to all");
    assert!(harness.query_by_label(&said(1)).is_none());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    harness.get_by_label(&said(3));
    harness.state_mut().app.library.selected.pop_first();
    harness.run();
    harness.get_by_label(&said(2));
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().app.library.viewer.is_some());
    assert!(harness.query_by_label(&said(3)).is_none(), "in the viewer only its photo changes");
}

#[test]
fn the_timeline_starts_with_the_latest_month_of_the_newest_year() {
    let dates = ["1998:05:01 10:00:00", "2026:01:04 10:00:00", "2026:08:09 10:00:00"];
    let names = ["a.jpg", "b.jpg", "c.jpg"];
    let mut photos: Vec<_> = names.iter().zip(dates).map(|(name, at)| entry(name, at)).collect();
    let mut rough = entry("d.jpg", dates[0]);
    rough.meta.taken = sin_catalog::When::years(1980, 1989);
    photos.push(rough);
    let mut harness = harness(app_of(photos));
    press(&mut harness, "Timeline");
    let rows = ["2026   2", "August   1", "January   1", "1998   1", "May   1", "1980s   1"];
    let tops = rows.map(|row| harness.get_by_label(row).rect().top());
    assert!(tops.is_sorted(), "{tops:?}");
}
