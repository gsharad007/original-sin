use std::fs::{self, File};

use super::*;

pub(crate) fn write(path: &Path, bytes: &[u8]) {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).expect("folder");
    }
    fs::write(path, bytes).expect("write");
}

/// A library with a photo, its sidecar and a folder of its own, and an
/// empty backup folder beside it.
pub(crate) fn places() -> (tempfile::TempDir, PathBuf, PathBuf) {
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

pub(crate) fn run(library: &Path, backup: &Path, deep: bool) -> Summary {
    let plan = Plan { library, backup, stamp: "2026-12-09 10-00", deep, scans: None };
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

/// Another 200 photos, more than are copied at once.
fn many(library: &Path) {
    (0..200).for_each(|at| write(&library.join(format!("many/{at}.jpg")), b"one of many"));
}

// WHY: a folder moved away stands for the disk, which Windows refuses while a file in it is open; `disk` tests the rest there
#[cfg(unix)]
#[test]
fn a_backup_whose_disk_drops_out_says_so_and_carries_on_once_it_is_back() {
    let (top, library, backup) = places();
    many(&library);
    let away = top.path().join("away");
    let plan = Plan { library: &library, backup: &backup, stamp: "now", deep: true, scans: None };
    let drops = |done: usize, _: usize| {
        if done == 1 {
            fs::rename(&backup, &away).expect("unplugged");
            fs::create_dir_all(&backup).expect("where it was mounted");
        }
    };
    let first = back_up(plan, &[], &Cancel::default(), &drops).expect("begun");
    assert_eq!((first.lost, first.failed), (true, vec![]));
    assert_eq!(library_files(&backup).0.len(), 0, "nothing is put in its place");
    fs::remove_dir_all(&backup).expect("empty");
    fs::rename(&away, &backup).expect("plugged in");
    let second = run(&library, &backup, true);
    assert_eq!((second.added + second.unchanged, second.lost), (203, false));
    assert_eq!(fs::read(backup.join("2024/a.jpg")).expect("copy"), b"photo a");
}

#[test]
fn what_cannot_be_listed_is_told() {
    let (top, library, _) = places();
    assert_eq!(library_files(&library).1, []);
    let (files, unlisted) = library_files(&top.path().join("missing"));
    assert_eq!(files, Vec::<std::path::PathBuf>::new());
    let [(path, why)] = &unlisted[..] else { panic!("one failure: {unlisted:?}") };
    assert_eq!(path, Path::new(""));
    assert!(why.starts_with("it could not be listed"), "{why}");
}

#[test]
fn a_backup_inside_the_library_or_holding_it_is_refused() {
    let (top, library, backup) = places();
    let inside = library.join("backup");
    fs::create_dir_all(&inside).expect("inside");
    for (from, to) in [(&library, &inside), (&library, &top.path().to_path_buf())] {
        let plan = Plan { library: from, backup: to, stamp: "s", deep: false, scans: None };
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
    many(&library);
    let cancel = Cancel::default();
    let told = std::cell::RefCell::new(Vec::new());
    let report = |done, total| {
        told.borrow_mut().push((done, total));
        if done == 1 {
            cancel.request();
        }
    };
    let plan = Plan { library: &library, backup: &backup, stamp: "s", deep: false, scans: None };
    let summary = back_up(plan, &[], &cancel, &report).expect("stopped");
    assert!(summary.stopped && (1..200).contains(&summary.added));
    let (made, _) = library_files(&backup);
    assert_eq!(made.len(), summary.added, "each begun is whole and counted");
    assert!(told.into_inner().into_iter().eq((1..=summary.added).map(|done| (done, 203))));
}

#[test]
fn a_copy_that_cannot_be_made_is_listed_and_leaves_nothing_behind() {
    let (_top, library, backup) = places();
    write(&backup.join("2024"), b"a file where the folder should be");
    let (summary, failed) = failing(&library, &backup);
    assert_eq!(failed, [PathBuf::from("2024/a.jpg"), PathBuf::from("2024/a.jpg.xmp")]);
    assert_eq!(summary.added, 1);
    let left = WalkDir::new(&backup).into_iter().filter_map(Result::ok);
    assert!(left.filter(|entry| is_unfinished(entry.path())).count() == 0, "no half copies");
}

#[test]
fn only_what_an_import_has_not_finished_is_left_out_of_a_backup() {
    let (_top, library, backup) = places();
    let importing = Unfinished::begun(&library, &library.join(".original-sin"));
    write(&importing.name_for(&library.join("b.jpg")).expect("named"), b"half");
    let looks_like = ["b.jpg.partial-backup", ".b.jpg.7.original-sin-partial"];
    for name in looks_like {
        write(&library.join(name), b"mine");
    }
    assert_eq!(run(&library, &backup, false).added, 5);
    assert!(looks_like.iter().all(|name| backup.join(name).is_file()));
}

#[test]
fn added_folders_are_backed_up_under_other_folders() {
    let (top, library, backup) = places();
    let other = top.path().join("disk/Photos");
    write(&other.join("2019/old.jpg"), b"old photo");
    let unplugged = top.path().join("unplugged");
    let plan = Plan { library: &library, backup: &backup, stamp: "s", deep: false, scans: None };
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
    let plan = Plan { library: &library, backup: &inside, stamp: "s", deep: false, scans: None };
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

mod earlier;

pub(crate) mod rewritten;
