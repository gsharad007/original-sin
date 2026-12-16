//! Searching by description: learnt from the Tools menu, switched on
//! beside the search box.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_library::points::Point;

use super::{State, harness, library_app};
use crate::app::library as lib;
use crate::app::tasks::Kind;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

/// The library searching for `beach`, its first photo looked at when
/// `looked` is set.
fn searching(looked: bool) -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(Kind::Export);
    if looked {
        let first = app.library.catalog.entries()[0].facts.content;
        app.library.points.extend([(first, Point::new(&[1.0, 0.0]))]);
    }
    app.library.query = "beach".into();
    harness(app)
}

fn reads(harness: &Harness<'static, State>, text: Option<&str>) -> bool {
    let wanted = text.map(str::to_owned);
    let read = |c: &crate::app::Cmd| matches!(c, crate::app::Cmd::Library(lib::Cmd::Read(t)) if *t == wanted);
    harness.state().sent.iter().any(read)
}

#[test]
fn learning_starts_from_the_tools_menu() {
    let mut harness = searching(false);
    press(&mut harness, "Tools");
    press(&mut harness, "Learn to search by description");
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::Look(_)))));
}

#[test]
fn describe_reads_the_words_until_switched_off() {
    let mut harness = searching(true);
    press(&mut harness, "\u{2728} Describe");
    assert!(harness.state().app.library.by_description);
    assert!(reads(&harness, Some("beach")));
    press(&mut harness, "\u{2728} Describe");
    assert!(!harness.state().app.library.by_description);
    assert!(reads(&harness, None));
}

#[test]
fn describe_waits_until_the_photos_are_looked_at() {
    let mut harness = searching(false);
    press(&mut harness, "\u{2728} Describe");
    let library = &harness.state().app.library;
    assert!(!library.by_description);
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("Learn to search")));
}
