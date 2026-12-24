//! What waited for a disk and cannot be written once it is back.

use super::*;

/// The desk with its disk away, and four stars waiting for a photo there.
fn waiting() -> Desk {
    let desk = Desk::new();
    drop(desk.open());
    desk.unplug();
    assert_eq!(desk.write("a.jpg", 0, &rated(4)), Vec::<String>::new());
    desk
}

#[test]
fn what_waited_goes_on_waiting_if_the_disk_goes_again_as_it_is_written() {
    let desk = waiting();
    let scans = crate::scans(&desk.cache());
    let seen_a_moment_ago = [(desk.disk(), true)];
    assert_eq!(settle(&desk.root(), &seen_a_moment_ago, Some(&scans)).len(), 1);
    fs::create_dir(desk.disk()).expect("an empty mount point");
    assert_eq!(settle(&desk.root(), &seen_a_moment_ago, Some(&scans)).len(), 1);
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
