use sin_catalog::{Albums, Catalog, Quality};

use super::*;
use crate::app::library::testing::{entry, library};

/// A library of five shots, the first three a burst from one camera.
fn shots() -> Library {
    let shot = |name: &str, when: &str| {
        let mut entry = entry(name, when);
        entry.facts.camera = sin_core::Camera::parse("pixel");
        entry
    };
    let entries = vec![
        shot("a.jpg", "2024:03:01 10:00:00"),
        shot("b.jpg", "2024:03:01 10:00:01"),
        shot("c.jpg", "2024:03:01 10:00:02"),
        shot("d.jpg", "2024:03:01 11:00:00"),
        shot("e.mp4", "2024:03:01 11:00:01"),
    ];
    let mut library = Library { root: Some("/lib".into()), ..Library::default() };
    library.adopt(Catalog::new(entries, Albums::default()), None);
    library
}

/// What judging found: b sharpest, c blurry with a blink.
fn judged(library: &Library) -> Qualities {
    let mut qualities = library.qualities.clone();
    let quality = |sharpness, eyes_closed| Quality { sharpness, faces: 1, eyes_closed };
    let found = [("a.jpg", quality(40, 0)), ("b.jpg", quality(80, 0)), ("c.jpg", quality(5, 1))];
    let at = |name: &str| library.catalog.find(std::path::Path::new(name)).expect("there");
    let content = |name| library.catalog.entries()[at(name)].facts.content;
    qualities.extend(found.map(|(name, quality)| (content(name), quality)));
    qualities
}

#[test]
fn photos_are_judged_once_in_the_background() {
    let mut library = shots();
    let commands = library.judging(Msg::Judge);
    let Some(Cmd::Judge(judging)) = commands.first() else { panic!("{commands:?}") };
    assert_eq!(judging.photos.len(), 4, "videos are not judged");
    assert!(library.tasks.is_running(Kind::Judging));
    assert!(library.judging(Msg::Judge).is_empty(), "one at a time");
    let found = judged(&library);
    drop(library.judging(Msg::Done(Ok(found))));
    assert!(!library.tasks.is_running(Kind::Judging));
    let notice = library.notice.clone().unwrap_or_default();
    assert_eq!(notice, "1 photo looks blurry, 1 with eyes shut, 3 in bursts.");
    assert_eq!((library.overview.blurry, library.overview.closed_eyes), (1, 1));
    let commands = library.judging(Msg::Judge);
    let Some(Cmd::Judge(judging)) = commands.first() else { panic!("{commands:?}") };
    assert_eq!(judging.photos.len(), 1, "only d is left");
}

#[test]
fn late_or_failed_judging_is_told_or_dropped() {
    let mut library = library(&["a.jpg"]);
    drop(library.judging(Msg::Done(Err("late".into()))));
    assert_eq!(library.notice, None);
    library.tasks.start(Kind::Judging, 0);
    drop(library.judging(Msg::Done(Err("no model".into()))));
    assert_eq!(library.notice.as_deref(), Some("no model"));
    assert!(Library::default().judging(Msg::Judge).is_empty(), "no library open");
    let mut judged = library.qualities.clone();
    judged.extend([(library.catalog.entries()[0].facts.content, Quality::default())]);
    library.qualities = judged;
    assert_eq!(library.judging(Msg::Judge), Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("Every photo has been judged."));
}

#[test]
fn keeping_the_best_rejects_the_rest_of_each_burst_and_undoes() {
    let mut library = shots();
    library.tasks.start(Kind::Judging, 0);
    let found = judged(&library);
    drop(library.judging(Msg::Done(Ok(found))));
    let a = library.catalog.find(std::path::Path::new("a.jpg")).expect("a");
    drop(library.catalog.apply(&[a], &Edit::Flag(Flag::Picked)));
    drop(library.judging(Msg::KeepBest));
    let flags: Vec<Flag> = library.catalog.entries().iter().map(|e| e.meta.flag).collect();
    assert_eq!(flags[..3], [Flag::Picked, Flag::Unflagged, Flag::Rejected]);
    assert_eq!(library.collection, Collection::Bursts);
    assert_eq!(
        library.notice.as_deref(),
        Some("Rejected 1 photo, keeping the best of each burst.")
    );
    drop(library.undo());
    assert!(library.catalog.entries().iter().all(|e| e.meta.flag != Flag::Rejected));
}
