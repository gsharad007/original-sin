//! The Tag menu under the photos: tags in use to click, and new ones to
//! type.

use super::*;

/// A library where `beach` is on two photos and `Places/France` on one,
/// with the untagged `d.jpg` chosen.
fn tagged() -> Harness<'static, State> {
    let tags = [("a.jpg", "beach"), ("b.jpg", "beach"), ("c.jpg", "Places/France"), ("d.jpg", "")];
    let photos = tags.map(|(name, tag)| {
        let mut entry = entry(name, "2024:03:01 10:00:00");
        entry.meta.tags.extend(Tag::parse(tag));
        entry
    });
    let mut app = app_of(photos.into());
    let last = app.library.catalog.find(std::path::Path::new("d.jpg"));
    app.library.selected = last.into_iter().collect();
    app.library.focus = last;
    let mut harness = harness(app);
    press(&mut harness, "Tag");
    harness
}

fn tags_of_d(harness: &Harness<'static, State>) -> Vec<String> {
    let library = &harness.state().app.library;
    let at = library.catalog.find(std::path::Path::new("d.jpg")).expect("d");
    library.catalog.entries()[at].meta.tags.iter().map(ToString::to_string).collect()
}

#[test]
fn tags_in_use_are_listed_the_most_used_first_and_put_on_with_a_click() {
    let mut harness = tagged();
    let tops = ["beach 2", "Places 1", "Places/France 1"];
    let tops = tops.map(|tag| harness.get_by_label(tag).rect().top());
    assert!(tops.is_sorted(), "{tops:?}");
    press(&mut harness, "Places/France 1");
    assert_eq!(tags_of_d(&harness), ["Places/France"]);
    assert!(harness.query_by_label("beach 2").is_none(), "the menu is done");
}

#[test]
fn a_few_tags_take_no_more_room_than_they_need() {
    let harness = tagged();
    let last = harness.get_by_label("Places/France 1").rect();
    let button = harness.get_by_role_and_label(Role::Button, "Tag").rect();
    let between = button.top() - last.bottom();
    assert!((0.0..40.0).contains(&between), "{between} between the last tag and the button");
}

#[test]
fn typing_narrows_the_tags_and_those_typed_before_are_put_on_too() {
    let mut harness = tagged();
    let field = |harness: &Harness<'static, State>| {
        harness.get_all_by_role(Role::TextInput).last().expect("the field").rect()
    };
    let before = field(&harness);
    harness.state_mut().app.library.draft_mut(Field::Tag).push_str("sunny, FRA");
    harness.run();
    assert_eq!(field(&harness), before, "the field stays put as the list narrows");
    assert!(harness.query_by_label("beach 2").is_none());
    press(&mut harness, "Places/France 1");
    let mut tags = tags_of_d(&harness);
    tags.sort();
    assert_eq!(tags, ["Places/France", "sunny"]);
    assert_eq!(harness.state().app.library.draft(Field::Tag), "");
}
