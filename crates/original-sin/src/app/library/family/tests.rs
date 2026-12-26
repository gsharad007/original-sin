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
    let job = updating(&mut library);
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

/// What bringing the shared albums up to date asks for.
fn updating(library: &mut Library) -> Updating {
    let mut commands = library.family(Msg::Update);
    match (commands.pop(), commands.is_empty()) {
        (Some(Cmd::Family(job)), true) => *job,
        other => panic!("{other:?}"),
    }
}

#[test]
fn photos_not_in_sight_are_told_apart_from_photos_taken_out() {
    let mut library = with_trip();
    let elsewhere = Path::new(if cfg!(windows) { "D:/usb/d.jpg" } else { "/usb/d.jpg" });
    library.catalog.albums.add("Trip", [elsewhere]);
    library.shares.set("Trip", Share::new(ann(), false));
    let away: Vec<BTreeSet<String>> =
        updating(&mut library).albums.into_iter().map(|album| album.away).collect();
    assert_eq!(away, [BTreeSet::from([Albums::key(elsewhere)])]);
}

#[test]
fn people_left_out_of_the_dialog_are_no_longer_shared_with() {
    let mut library = with_trip();
    let both = addresses("ann@example.com, bob@example.com");
    library.shares.set("Trip", Share::new(both, true));
    library.family(Msg::Open("Trip".into()));
    library.family(Msg::People("ann@example.com".into()));
    library.family(Msg::CanAdd(false));
    drop(library.family(Msg::Share));
    let trip = library.shares.get("Trip").expect("shared");
    assert_eq!((&trip.people, trip.can_add), (&ann(), false));
}

#[test]
fn a_change_made_while_updating_says_when_drive_hears_of_it() {
    let mut library = with_trip();
    library.tasks.start(Kind::Family, 1);
    library.family(Msg::Open("Trip".into()));
    library.family(Msg::People("ann@example.com".into()));
    assert!(matches!(&library.family(Msg::Share)[..], [Cmd::SaveShares { .. }]));
    assert!(library.notice.as_deref().is_some_and(|why| why.contains("when you next update")));
}

mod answers;
mod deleted;
