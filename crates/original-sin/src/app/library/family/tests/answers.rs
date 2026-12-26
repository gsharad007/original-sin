//! What an update of the shared albums did, taken in.

use super::*;

/// "Trip" updated in folder F1: two photos sent, these received.
fn trip_update(received: Vec<PathBuf>) -> Update {
    let mut share = Share::new(BTreeSet::new(), false);
    share.folder = "F1".into();
    Update { name: "Trip".into(), share, received, sent: 2, ..Update::default() }
}

#[test]
fn what_family_added_joins_the_album_and_is_kept() {
    let mut library = with_trip();
    library.shares.set("Trip", Share::new(ann(), false));
    library.tasks.start(Kind::Family, 2);
    let added = PathBuf::from("Shared albums/Trip/beach.jpg");
    let update = trip_update(vec![added.clone()]);
    let commands = library.family(Msg::Updated("/lib".into(), Ok(vec![update])));
    let [Cmd::SaveShares { shares, .. }, Cmd::SaveAlbums { albums, .. }] = &commands[..] else {
        panic!("{commands:?}")
    };
    let trip = shares.get("Trip").expect("kept");
    assert_eq!((trip.folder.as_str(), &trip.people), ("F1", &ann()), "people added meanwhile stay");
    assert!(albums.contains("Trip", &added));
    assert_eq!(
        library.notice.as_deref(),
        Some("Updated \u{201c}Trip\u{201d}. 2 photos sent, 1 photo added by family.")
    );
    assert!(library.tasks.get(Kind::Family).is_none());
}

#[test]
fn someone_taken_off_while_updating_stays_off() {
    let mut library = with_trip();
    let mut before = Share::new(addresses("ann@example.com, bob@example.com"), true);
    before.told.clone_from(&before.people);
    library.shares.set("Trip", before.clone());
    let mut now = before.clone();
    now.set_people(ann(), false);
    library.shares.set("Trip", now);
    let update = Update { name: "Trip".into(), share: before, ..Update::default() };
    drop(library.family(Msg::Updated("/lib".into(), Ok(vec![update]))));
    let trip = library.shares.get("Trip").expect("kept");
    assert_eq!((&trip.people, trip.can_add), (&ann(), false));
    assert_eq!(trip.unwanted(), ["bob@example.com"], "to take off at the next update");
}

#[test]
fn copies_another_computer_sent_read_in_while_updating_are_kept() {
    let mut library = with_trip();
    let mut now = Share::new(ann(), false);
    now.sent_copy("c.mp4", "d7", "look c");
    now.sent_copy("a.jpg", "d9", "look a there");
    library.shares.set("Trip", now);
    let mut update = trip_update(Vec::new());
    update.share.sent_copy("a.jpg", "d1", "look a");
    drop(library.family(Msg::Updated("/lib".into(), Ok(vec![update]))));
    let trip = library.shares.get("Trip").expect("kept");
    let sent: Vec<(&str, &str)> =
        trip.sent.iter().map(|(key, copy)| (key.as_str(), copy.id.as_str())).collect();
    assert_eq!(sent, [("a.jpg", "d1"), ("c.mp4", "d7")], "neither computer's copy is forgotten");
    assert!(trip.stale.contains("d9"), "the other copy of a.jpg is binned, never fetched");
    assert_eq!((trip.folder.as_str(), &trip.people), ("F1", &ann()));
}

#[test]
fn an_answer_for_another_library_is_kept_there_and_a_failure_changes_nothing() {
    let mut library = with_trip();
    library.shares.set("Trip", Share::new(ann(), false));
    library.tasks.start(Kind::Family, 1);
    let updates = vec![trip_update(Vec::new())];
    let kept = library.family(Msg::Updated("/other".into(), Ok(updates.clone())));
    assert_eq!(kept, [Cmd::KeepUpdates { root: "/other".into(), updates }]);
    let trip = library.shares.get("Trip").map(|share| (share.people.len(), share.folder.as_str()));
    assert_eq!(trip, Some((1, "")));
    let failed = library.family(Msg::Updated("/other".into(), Err("offline".into())));
    assert_eq!((failed, library.notice.as_deref()), (Vec::<Cmd>::new(), None));
    assert!(library.tasks.is_running(Kind::Family), "this library's own goes on");
    let failed = library.family(Msg::Updated("/lib".into(), Err("offline".into())));
    assert_eq!(failed, Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("Could not update the shared albums: offline"));
}

#[test]
fn an_answer_that_comes_while_the_library_opens_is_read_with_it() {
    let mut library = Library { root: Some("/lib".into()), ..Library::default() };
    let updates = vec![trip_update(Vec::new())];
    let kept = library.family(Msg::Updated("/lib".into(), Ok(updates.clone())));
    assert_eq!(kept, [Cmd::KeepUpdates { root: "/lib".into(), updates }]);
    assert!(library.noticed, "read again once it is open");
}

#[test]
fn the_notice_counts_albums_and_tells_what_could_not_be_done() {
    let one = Update {
        name: "Trip".into(),
        removed: 1,
        failed: vec!["a.jpg: busy".into()],
        ..Update::default()
    };
    assert_eq!(
        told(std::slice::from_ref(&one)),
        "Updated \u{201c}Trip\u{201d}. 1 photo taken out. Not done: a.jpg: busy"
    );
    let two = Update {
        name: "Party".into(),
        stopped: true,
        failed: vec!["b.jpg: gone".into()],
        ..Update::default()
    };
    assert_eq!(
        told(&[one, two]),
        "Stopped updating 2 shared albums. 1 photo taken out. 2 things not done, the first: a.jpg: busy"
    );
}
