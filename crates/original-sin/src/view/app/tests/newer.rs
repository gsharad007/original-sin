//! Being told of a newer version, and getting it.

use sin_cloud::releases::Release;

use super::*;
use crate::app::updates::{self, Updates, Way};

#[test]
fn a_newer_version_opens_its_page_and_the_name_holds_the_setting() {
    let mut app = App::default();
    let page = "https://github.com/a/b/releases/tag/v9.0.0".to_owned();
    app.updates.newer = Some(Release { version: "9.0.0".into(), page });
    let mut harness = harness(app);
    harness.get_by_label("Version 9.0.0 is out").click();
    harness.run();
    let opened = asked_for(&harness, |command| {
        matches!(command, crate::app::Cmd::Updates(updates::Cmd::OpenPage(_)))
    });
    assert!(opened && harness.state().app.updates.newer.is_none());
    harness.get_by_label(crate::text::TITLE).click();
    harness.run();
    harness.get_by_label(&format!("Version {}", updates::VERSION));
    harness.get_by_label("Tell me when a newer version is out").click();
    harness.run();
    assert!(!harness.state().app.updates.check);
}

#[test]
fn a_newer_version_is_fetched_in_the_same_place_and_size() {
    let page = "https://github.com/a/b/releases/tag/v9.0.0".to_owned();
    let release = Release { version: "9.0.0".into(), page };
    let updates = Updates { newer: Some(release), way: Way::InPlace, ..Updates::default() };
    let app = App { updates, ..App::default() };
    let mut harness = harness(app);
    let place = harness.get_by_label("Version 9.0.0 is out").rect();
    harness.get_by_label("Version 9.0.0 is out").click();
    harness.run();
    assert!(asked_for(&harness, |cmd| matches!(
        cmd,
        crate::app::Cmd::Updates(updates::Cmd::Fetch(_))
    )));
    assert_eq!(harness.get_by_label("Getting version 9.0.0").rect(), place);
    for (whole, label) in [(true, "Version 9.0.0 is ready"), (false, "Version 9.0.0 failed")] {
        drop(harness.state_mut().app.step(updates::Msg::Fetched(whole).into()));
        harness.run();
        assert_eq!(harness.get_by_label(label).rect(), place, "{label}");
    }
    harness.state_mut().app.updates.way = Way::Store;
    harness.get_by_label(crate::text::TITLE).click();
    harness.run();
    assert!(harness.query_by_label("Tell me when a newer version is out").is_none());
}
