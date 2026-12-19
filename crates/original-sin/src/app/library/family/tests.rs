use std::path::Path;

use sin_catalog::shares::Share;

use super::*;
use crate::app::library::testing::library;

/// A library of a.jpg, b.jpg and c.mp4 with the album "Trip" of a.jpg and
/// c.mp4.
fn with_trip() -> Library {
    let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
    library.catalog.albums.add("Trip", [Path::new("a.jpg"), Path::new("c.mp4")]);
    library
}

fn ann() -> BTreeSet<String> {
    BTreeSet::from(["ann@example.com".to_owned()])
}

#[test]
fn addresses_are_split_and_words_without_an_at_dropped() {
    let found = addresses("Ann@Example.com, bob@example.com;cy@example.com\nnot an address");
    let found: Vec<&str> = found.iter().map(String::as_str).collect();
    assert_eq!(found, ["ann@example.com", "bob@example.com", "cy@example.com"]);
}

/// The one album's photos: key, file name, and whether sent whole.
fn photos_of(job: &Updating) -> Vec<(&str, &str, bool)> {
    let [album] = &job.albums[..] else { panic!("one album") };
    assert!(album.photos.iter().all(|photo| photo.look.len() == 32));
    let photos = album.photos.iter();
    photos.map(|photo| (photo.key.as_str(), photo.item.file_name.as_str(), photo.whole)).collect()
}

#[test]
fn sharing_an_album_keeps_it_and_sends_its_photos_and_videos() {
    let mut library = with_trip();
    library.family(Msg::Open("Trip".into()));
    assert_eq!(library.sharing.album.as_deref(), Some("Trip"));
    library.family(Msg::People("Ann@example.com".into()));
    library.family(Msg::CanAdd(true));
    let commands = library.family(Msg::Share);
    let [Cmd::SaveShares { shares, .. }, Cmd::Family(job)] = &commands[..] else {
        panic!("{commands:?}")
    };
    assert_eq!(
        shares.get("Trip").map(|share| (&share.people, share.can_add)),
        Some((&ann(), true))
    );
    assert_eq!(photos_of(job), [("a.jpg", "a.jpg", false), ("c.mp4", "c.mp4", true)]);
    assert_eq!(library.sharing.album, None);
    assert_eq!(library.tasks.get(Kind::Family).map(|task| task.total), Some(2));
}

#[test]
fn sharing_needs_an_address_and_a_shared_album_opens_with_its_people() {
    let mut library = with_trip();
    library.family(Msg::Open("Trip".into()));
    library.family(Msg::People("nobody".into()));
    assert_eq!(library.family(Msg::Share), Vec::<Cmd>::new());
    assert_eq!(library.sharing.album.as_deref(), Some("Trip"), "the dialog stays");
    assert_eq!(library.notice.as_deref(), Some("Write the email address of at least one person."));
    library.shares.set("Trip", Share::new(ann(), true));
    library.family(Msg::Open("Trip".into()));
    assert_eq!(
        (library.sharing.people.as_str(), library.sharing.can_add),
        ("ann@example.com", true)
    );
    library.family(Msg::Close);
    assert_eq!(library.sharing.album, None);
    assert_eq!(library.family(Msg::Share), Vec::<Cmd>::new(), "nothing to share");
}

#[test]
fn updating_skips_deleted_albums_and_says_when_none_are_shared() {
    let mut library = with_trip();
    assert_eq!(library.family(Msg::Update), Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("No albums are shared yet."));
    library.shares.set("Trip", Share::new(ann(), false));
    library.shares.set("Gone", Share::new(ann(), false));
    let commands = library.family(Msg::Update);
    let [Cmd::Family(job)] = &commands[..] else { panic!("{commands:?}") };
    let names: Vec<&str> = job.albums.iter().map(|album| album.name.as_str()).collect();
    assert_eq!(names, ["Trip"]);
}

#[test]
fn stopping_forgets_the_album_and_keeps_the_record() {
    let mut library = with_trip();
    assert_eq!(library.family(Msg::Stop("Trip".into())), Vec::<Cmd>::new());
    library.shares.set("Trip", Share::new(ann(), false));
    let commands = library.family(Msg::Stop("Trip".into()));
    assert!(matches!(&commands[..], [Cmd::SaveShares { shares, .. }] if shares.is_empty()));
    assert!(
        library
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("remove it in Google Drive"))
    );
}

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
fn an_answer_for_another_library_or_a_failure_changes_nothing() {
    let mut library = with_trip();
    library.shares.set("Trip", Share::new(ann(), false));
    let other = Update { name: "Trip".into(), ..Update::default() };
    assert_eq!(library.family(Msg::Updated("/other".into(), Ok(vec![other]))), Vec::<Cmd>::new());
    assert_eq!(library.shares.get("Trip").map(|share| share.people.len()), Some(1));
    let failed = library.family(Msg::Updated("/lib".into(), Err("offline".into())));
    assert_eq!(failed, Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("Could not update the shared albums: offline"));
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
