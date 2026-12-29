//! Copies that differ from the library, and the earlier ones kept.

use super::*;
use crate::copying::same_content;

#[test]
fn a_changed_file_is_copied_again_and_its_earlier_copy_kept() {
    let (_top, library, backup) = places();
    drop(run(&library, &backup, false));
    write(&library.join("2024/a.jpg.xmp"), b"<xmp rating='5'/>");
    fs::remove_file(library.join("2024/a.jpg")).expect("remove");
    let summary = run(&library, &backup, false);
    assert_eq!((summary.added, summary.replaced, summary.unchanged), (0, 1, 1));
    assert_eq!(fs::read(backup.join("2024/a.jpg.xmp")).expect("new"), b"<xmp rating='5'/>");
    let aside = backup.join(OWN_FOLDER).join("replaced/2026-12-09 10-00/2024/a.jpg.xmp");
    assert_eq!(fs::read(aside).expect("kept"), b"<xmp/>");
    assert!(backup.join("2024/a.jpg").exists(), "nothing is deleted from the backup");
}

#[test]
fn a_deep_backup_finds_copies_that_differ_at_the_same_size_and_time() {
    let (_top, library, backup) = places();
    drop(run(&library, &backup, false));
    let copy = backup.join("2024/a.jpg");
    let time = fs::metadata(&copy).and_then(|m| m.modified()).expect("time");
    fs::write(&copy, b"photo b").expect("damage");
    File::options().write(true).open(&copy).and_then(|f| f.set_modified(time)).expect("time");
    assert_eq!(run(&library, &backup, false).unchanged, 3, "size and time alone miss it");
    let deep = run(&library, &backup, true);
    assert_eq!((deep.replaced, deep.unchanged), (1, 2));
    assert_eq!(fs::read(&copy).expect("copy"), b"photo a");
}

#[test]
fn earlier_copies_kept_in_the_same_minute_do_not_replace_each_other() {
    let (_top, library, backup) = places();
    let photo = library.join("2024/a.jpg");
    for version in ["photo a", "photo a, brighter", "photo a, brighter still"] {
        write(&photo, version.as_bytes());
        drop(run(&library, &backup, false));
    }
    let replaced = backup.join(OWN_FOLDER).join("replaced");
    let kept = |folder| fs::read(replaced.join(folder).join("2024/a.jpg")).expect("kept");
    assert_eq!(kept("2026-12-09 10-00"), b"photo a");
    assert_eq!(kept("2026-12-09 10-00 (2)"), b"photo a, brighter");
}

#[test]
fn a_copy_that_cannot_be_read_counts_as_differing() {
    let (_top, library, backup) = places();
    let photo = library.join("2024/a.jpg");
    assert_eq!(same_content(&photo, &photo), Ok(true));
    assert_eq!(same_content(&photo, &backup), Ok(false), "so that it is copied again");
    assert!(same_content(&backup, &photo).is_err(), "the library's own file has to be read");
}
