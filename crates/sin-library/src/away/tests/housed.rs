//! Photos of a disk brought back from a backup into the library itself.

use super::*;
use crate::{load_albums, save_albums};

/// The desk with its disk away, two photos of it in an album, stars that
/// wait for one, and that one brought back into the library.
fn brought_back() -> (Desk, [(PathBuf, PathBuf); 1]) {
    let desk = waiting();
    let mut albums = load_albums(&desk.root());
    let (one, other) = (desk.photo("a.jpg"), desk.photo("2020/b.jpg"));
    assert!(albums.add("Trip", [one.as_path(), other.as_path()]));
    save_albums(&desk.root(), &albums).expect("saved");
    fs::copy(desk.root().join("own.jpg"), desk.root().join("back.jpg")).expect("brought back");
    (desk, [(one, "back.jpg".into())])
}

fn trip(desk: &Desk) -> Vec<PathBuf> {
    load_albums(&desk.root()).members("Trip")
}

#[test]
fn a_photo_of_a_dead_disk_takes_its_albums_and_what_waited_along() {
    let (desk, brought) = brought_back();
    house(&desk.root(), None, &brought).expect("housed");
    assert_eq!(trip(&desk), [desk.photo("2020/b.jpg"), "back.jpg".into()]);
    assert_eq!(read_meta(&desk.root(), "back.jpg".as_ref()), rated(4));
    assert_eq!(fs::read_to_string(notes::waiting(&desk.root())).expect("waiting"), "");
}

#[test]
fn a_photo_still_known_on_a_disk_that_is_away_keeps_its_place_too() {
    let (desk, brought) = brought_back();
    let scans = crate::scans(&desk.cache());
    house(&desk.root(), Some(&scans), &brought).expect("housed");
    assert_eq!(trip(&desk).len(), 3, "both of them, and the other");
    desk.plug_in();
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)], "what waited still does");
}

#[test]
fn a_photo_that_was_not_brought_back_after_all_stays_as_it_was() {
    let (desk, [(from, _)]) = brought_back();
    house(&desk.root(), None, &[(from.clone(), "nowhere.jpg".into())]).expect("nothing to do");
    assert!(trip(&desk).contains(&from));
}
