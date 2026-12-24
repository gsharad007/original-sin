//! What waited for a disk and cannot be written once it is back.

use super::*;

#[test]
fn what_waited_goes_on_waiting_if_the_disk_goes_again_as_it_is_written() {
    let desk = waiting();
    let scans = crate::scans(&desk.cache());
    let seen_a_moment_ago = [(desk.disk(), true)];
    assert_eq!(settle(&desk.root(), &seen_a_moment_ago, Some(&scans)).failed.len(), 1);
    fs::create_dir(desk.disk()).expect("an empty mount point");
    assert_eq!(settle(&desk.root(), &seen_a_moment_ago, Some(&scans)).failed.len(), 1);
    fs::remove_dir(desk.disk()).expect("unmounted");
    desk.plug_in();
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)]);
}

#[test]
fn what_cannot_be_written_once_the_disk_is_back_goes_on_waiting() {
    let desk = waiting();
    desk.plug_in();
    let in_the_way = desk.photo("a.jpg.xmp/note");
    fs::create_dir_all(&in_the_way).expect("a folder where the sidecar goes");
    let failed = desk.open().unreadable;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0].path, desk.photo("a.jpg"));
    fs::remove_dir(&in_the_way).expect("made way");
    fs::remove_dir(desk.photo("a.jpg.xmp")).expect("made way");
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)]);
}

#[test]
fn what_waited_follows_a_photo_moved_while_its_disk_was_away() {
    let desk = waiting();
    assert_eq!(desk.write("a.jpg", 1, &rated(2)), Vec::<String>::new());
    desk.plug_in();
    let sorted = desk.photo("2021/beach.jpg");
    fs::create_dir_all(sorted.parent().expect("folder")).expect("folder");
    fs::rename(desk.photo("a.jpg"), &sorted).expect("sorted on another computer");
    write_meta(&desk.root(), &sorted, &tagged(&Meta::default(), "sea")).expect("said there");
    let stars = [("b.jpg", 0), ("beach.jpg", 4), ("beach.jpg (copy 1)", 2)];
    assert_eq!(named(&desk.stars()), stars);
    assert_eq!(read_meta(&desk.root(), &sorted), tagged(&rated(4), "sea"), "beside the photo");
    assert_eq!(fs::read_to_string(notes::strays(&desk.root())).expect("strays"), "");
}

#[test]
fn what_waited_for_a_photo_that_is_gone_is_kept_until_it_turns_up() {
    let desk = waiting();
    desk.plug_in();
    let elsewhere = desk.folder.path().join("a.jpg");
    fs::rename(desk.photo("a.jpg"), &elsewhere).expect("taken off the disk");
    assert_eq!(desk.open().unreadable.len(), 1, "said once");
    assert_eq!(named(&desk.stars()), [("b.jpg", 0)]);
    fs::copy(desk.photo("2020/b.jpg"), desk.photo("c.jpg")).expect("another photo");
    assert_eq!(named(&desk.stars()), [("b.jpg", 0), ("c.jpg", 0)]);
    fs::rename(&elsewhere, desk.photo("found.jpg")).expect("back under another name");
    assert_eq!(named(&desk.stars()), [("b.jpg", 0), ("c.jpg", 0), ("found.jpg", 4)]);
}

#[test]
fn what_waited_is_not_lost_when_the_first_opening_is_stopped() {
    let desk = waiting();
    desk.plug_in();
    fs::rename(desk.photo("a.jpg"), desk.photo("moved.jpg")).expect("moved");
    let scans = crate::scans(&desk.cache());
    assert_eq!(settle(&desk.root(), &[(desk.disk(), true)], Some(&scans)).gone.len(), 1);
    let read = sin_engine::index(&desk.disk(), Some(&scans), &Cancel::default(), &|_| {});
    assert_eq!(read.expect("read, but no further").facts.len(), 2);
    assert_eq!(named(&desk.stars()), [("b.jpg", 0), ("moved.jpg", 4)]);
}
