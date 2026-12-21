use std::time::UNIX_EPOCH;

use super::*;

fn write(path: &Path, bytes: &[u8]) {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).expect("folder");
    }
    fs::write(path, bytes).expect("write");
}

/// A library with a photo, its sidecar and a folder of its own, and an
/// empty backup folder beside it.
fn places() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let top = tempfile::tempdir().expect("temp");
    let (library, backup) = (top.path().join("library"), top.path().join("backup"));
    write(&library.join("2024/a.jpg"), b"photo a");
    write(&library.join("2024/a.jpg.xmp"), b"<xmp/>");
    write(&library.join(".original-sin/albums.json"), b"{}");
    fs::create_dir_all(&backup).expect("backup");
    (top, library, backup)
}

/// A quick backup, and the files it could not copy.
fn failing(library: &Path, backup: &Path) -> (Summary, Vec<PathBuf>) {
    let summary = run(library, backup, false);
    let failed = summary.failed.iter().map(|(path, _)| path.clone()).collect();
    (summary, failed)
}

fn run(library: &Path, backup: &Path, deep: bool) -> Summary {
    let plan = Plan { library, backup, stamp: "2026-12-09 10-00", deep };
    back_up(plan, &[], &Cancel::default(), &|_, _| {}).expect("backed up")
}

#[test]
fn every_file_is_copied_with_its_time_and_only_once() {
    let (_top, library, backup) = places();
    let first = run(&library, &backup, false);
    assert_eq!((first.added, first.replaced, first.unchanged), (3, 0, 0));
    assert_eq!(fs::read(backup.join("2024/a.jpg")).expect("copy"), b"photo a");
    assert_eq!(fs::read(backup.join(".original-sin/albums.json")).expect("copy"), b"{}");
    let time = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).expect("time");
    assert_eq!(time(&backup.join("2024/a.jpg")), time(&library.join("2024/a.jpg")));
    let second = run(&library, &backup, false);
    assert_eq!((second.added, second.replaced, second.unchanged), (0, 0, 3));
    assert!(second.failed.is_empty() && !second.stopped);
}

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
fn a_backup_inside_the_library_or_holding_it_is_refused() {
    let (top, library, backup) = places();
    let inside = library.join("backup");
    fs::create_dir_all(&inside).expect("inside");
    for (from, to) in [(&library, &inside), (&library, &top.path().to_path_buf())] {
        let plan = Plan { library: from, backup: to, stamp: "s", deep: false };
        let refused = back_up(plan, &[], &Cancel::default(), &|_, _| {});
        assert!(refused.is_err_and(|why| why.contains("outside the library")));
    }
    let missing = top.path().join("missing");
    assert!(check_places(&library, &missing).is_err_and(|why| why.contains("cannot be reached")));
    assert!(check_places(&missing, &backup).is_err_and(|why| why.contains("cannot be read")));
}

#[test]
fn stopping_ends_it_between_files_and_progress_is_told() {
    let (_top, library, backup) = places();
    let cancel = Cancel::default();
    let told = std::cell::RefCell::new(Vec::new());
    let report = |done, total| {
        told.borrow_mut().push((done, total));
        if done == 1 {
            cancel.request();
        }
    };
    let plan = Plan { library: &library, backup: &backup, stamp: "s", deep: false };
    let summary = back_up(plan, &[], &cancel, &report).expect("stopped");
    assert!(summary.stopped && summary.added == 1);
    assert_eq!(told.into_inner(), [(1, 3)]);
}

#[test]
fn a_copy_that_cannot_be_made_is_listed_and_leaves_nothing_behind() {
    let (_top, library, backup) = places();
    write(&backup.join("2024"), b"a file where the folder should be");
    let (summary, failed) = failing(&library, &backup);
    assert_eq!(failed, [PathBuf::from("2024/a.jpg"), PathBuf::from("2024/a.jpg.xmp")]);
    assert_eq!(summary.added, 1);
    assert!(verify(&library.join("2024/a.jpg"), blake3::hash(b"other")).is_err());
    let left = WalkDir::new(&backup).into_iter().filter_map(Result::ok);
    assert!(left.filter(|entry| is_partial(entry.path())).count() == 0, "no half copies");
}

#[test]
fn a_copy_that_fails_part_way_keeps_nothing() {
    let (_top, library, backup) = places();
    fs::create_dir_all(backup.join("2024/a.jpg.partial-backup")).expect("in the way");
    let (_, failed) = failing(&library, &backup);
    assert_eq!(failed, [PathBuf::from("2024/a.jpg")]);
    assert!(!backup.join("2024/a.jpg").exists());
}

#[test]
fn half_written_copies_are_not_backed_up_and_times_compare_loosely() {
    let (_top, library, backup) = places();
    write(&library.join("b.jpg.partial-backup"), b"half");
    assert_eq!(run(&library, &backup, false).added, 3);
    let file = |seconds| {
        let path = backup.join("t");
        let made = File::create(&path).expect("file");
        made.set_modified(UNIX_EPOCH + Duration::from_secs(seconds)).expect("time");
        fs::metadata(&path).expect("facts")
    };
    let (early, late, later) = (file(1000), file(1001), file(1010));
    assert!(same_file(&early, &late) && !same_file(&early, &later));
}

#[test]
fn added_folders_are_backed_up_under_other_folders() {
    let (top, library, backup) = places();
    let other = top.path().join("disk/Photos");
    write(&other.join("2019/old.jpg"), b"old photo");
    let unplugged = top.path().join("unplugged");
    let plan = Plan { library: &library, backup: &backup, stamp: "s", deep: false };
    let others = [other.clone(), unplugged.clone()];
    let summary = back_up(plan, &others, &Cancel::default(), &|_, _| {}).expect("backed up");
    assert_eq!(summary.added, 4);
    let copy = place_of(&backup, &other).join("2019/old.jpg");
    assert!(
        copy.starts_with(backup.join(OTHER_FOLDERS)) && copy.ends_with("disk/Photos/2019/old.jpg")
    );
    assert_eq!(fs::read(copy).expect("copy"), b"old photo");
    assert_eq!(summary.failed.len(), 1);
    assert_eq!(summary.failed[0].0, unplugged);
    assert!(summary.failed[0].1.contains("plug its disk in"));
}

#[test]
fn a_backup_inside_an_added_folder_is_refused() {
    let (top, library, _) = places();
    let other = top.path().join("other");
    let inside = other.join("backup");
    fs::create_dir_all(&inside).expect("inside");
    let plan = Plan { library: &library, backup: &inside, stamp: "s", deep: false };
    let refused = back_up(plan, &[other], &Cancel::default(), &|_, _| {});
    assert!(refused.is_err_and(|why| why.contains("outside the library")));
}

#[test]
fn a_drive_is_named_by_its_letters() {
    let backup = Path::new("backup");
    let place = place_of(backup, Path::new("/home/ada/Pictures"));
    assert_eq!(place, backup.join(OTHER_FOLDERS).join("home").join("ada").join("Pictures"));
}

#[cfg(windows)]
#[test]
fn a_windows_drive_is_named_by_its_letter() {
    let backup = Path::new("backup");
    let place = place_of(backup, Path::new(r"D:\Photos"));
    assert_eq!(place, backup.join(OTHER_FOLDERS).join("D").join("Photos"));
}
