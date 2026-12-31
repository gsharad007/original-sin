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

/// The disk back without the photo something waits for, and where that is.
fn without() -> (Desk, PathBuf) {
    let desk = waiting();
    desk.plug_in();
    let elsewhere = desk.folder.path().join("a.jpg");
    fs::rename(desk.photo("a.jpg"), &elsewhere).expect("taken off the disk");
    (desk, elsewhere)
}

#[test]
fn what_waited_for_a_photo_that_is_gone_is_kept_until_it_turns_up() {
    let (desk, elsewhere) = without();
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
    let read = sin_engine::index(
        &desk.disk(),
        sin_engine::Memory { folder: Some(&scans), again: false },
        &Cancel::default(),
        &|_| {},
    );
    assert_eq!(read.expect("read, but no further").facts.len(), 2);
    assert_eq!(named(&desk.stars()), [("b.jpg", 0), ("moved.jpg", 4)]);
}

/// Puts another photo where `name` was on the disk.
fn replace(desk: &Desk, name: &str) {
    let other = DynamicImage::ImageRgb8(RgbImage::new(77, 33));
    fs::write(desk.photo(name), encode_jpeg(&other, 80)).expect("another photo");
}

#[test]
fn what_waited_is_not_said_of_another_photo_that_has_the_name_now() {
    let desk = waiting();
    desk.plug_in();
    fs::rename(desk.photo("a.jpg"), desk.photo("before.jpg")).expect("renamed elsewhere");
    replace(&desk, "a.jpg");
    assert_eq!(named(&desk.stars()), [("a.jpg", 0), ("b.jpg", 0), ("before.jpg", 4)]);
}

#[test]
fn what_waited_for_a_photo_that_was_replaced_is_kept_until_it_is_back() {
    let (desk, elsewhere) = without();
    replace(&desk, "a.jpg");
    write_meta(&desk.root(), &desk.photo("a.jpg"), &rated(1)).expect("said of the other");
    let told = desk.open().unreadable;
    assert!(matches!(&told[..], [one] if one.reason.contains("another photo")), "{told:?}");
    assert_eq!(named(&desk.stars()), [("a.jpg", 1), ("b.jpg", 0)]);
    fs::rename(&elsewhere, desk.photo("a.jpg")).expect("back in its place");
    fs::remove_file(desk.photo("a.jpg.xmp")).expect("with nothing said there");
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)]);
}

#[test]
fn two_photos_that_swapped_names_keep_what_waited_apart() {
    let desk = waiting();
    assert_eq!(desk.write("2020/b.jpg", 0, &rated(2)), Vec::<String>::new());
    desk.plug_in();
    let (a, b, spare) = (desk.photo("a.jpg"), desk.photo("2020/b.jpg"), desk.photo("spare"));
    for (from, to) in [(&a, &spare), (&b, &a), (&spare, &b)] {
        fs::rename(from, to).expect("swapped");
    }
    assert_eq!(named(&desk.stars()), [("a.jpg", 2), ("b.jpg", 4)]);
}

/// Adds this to the end of what waits, as if the disk had damaged it.
fn damage(desk: &Desk, more: &[u8]) {
    let file = notes::waiting(&desk.root());
    let noted = [fs::read(&file).expect("notes").as_slice(), more].concat();
    fs::write(file, noted).expect("damaged");
}

#[test]
fn a_damaged_note_costs_no_other_and_is_told_of_once_and_kept() {
    let desk = waiting();
    damage(&desk, b"[\"/x/\xff.jpg\",0,\"\"]\n");
    desk.plug_in();
    let told = desk.open().unreadable;
    let beside = notes::waiting(&desk.root()).with_extension("damaged");
    assert!(matches!(&told[..], [one] if one.path == beside), "{told:?}");
    assert!(told[0].reason.starts_with("1 note of what was said"), "{told:?}");
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)], "and told of no more");
    assert_eq!(fs::read(beside).expect("kept"), b"[\"/x/\xff.jpg\",0,\"\"]\n");
}

#[test]
fn a_note_cut_short_takes_none_after_it_along() {
    let desk = waiting();
    damage(&desk, b"not a note\n[\"/x/cut sh");
    for (name, copy, stars) in [("2020/b.jpg", 0, 5), ("a.jpg", 1, 2)] {
        assert_eq!(desk.write(name, copy, &rated(stars)), Vec::<String>::new());
    }
    let noted = fs::read_to_string(notes::waiting(&desk.root())).expect("notes");
    assert_eq!(noted.lines().filter(|line| line.is_empty()).count(), 0, "{noted}");
    desk.plug_in();
    let told = desk.open().unreadable;
    assert!(matches!(&told[..], [one] if one.reason.starts_with("2 notes of ")), "{told:?}");
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("a.jpg (copy 1)", 2), ("b.jpg", 5)]);
}

#[test]
fn notes_that_cannot_be_read_are_told_of_and_left_as_they_are() {
    let desk = waiting();
    let file = notes::waiting(&desk.root());
    let aside = file.with_extension("aside");
    fs::rename(&file, &aside).expect("aside");
    fs::create_dir(&file).expect("in the way");
    desk.plug_in();
    let told = desk.open().unreadable;
    assert!(matches!(&told[..], [one] if one.path == file), "{told:?}");
    fs::remove_dir(&file).expect("made way");
    fs::rename(&aside, &file).expect("back");
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)]);
}

#[test]
fn photos_that_share_a_sidecar_are_written_in_the_order_given() {
    let desk = Desk::new();
    let (raw, jpeg) = (desk.photo("shot.cr2"), desk.photo("shot.JPG"));
    fs::write(&raw, b"raw").expect("raw");
    fs::write(&jpeg, b"jpeg").expect("jpeg");
    fs::write(desk.photo("shot.xmp"), "").expect("shared");
    for last in [1, 5] {
        let items = [(raw.clone(), 0, rated(3).into()), (jpeg.clone(), 0, rated(last).into())];
        assert_eq!(write(&desk.root(), None, &items), []);
        assert_eq!(read_meta(&desk.root(), &raw), rated(last));
    }
}
