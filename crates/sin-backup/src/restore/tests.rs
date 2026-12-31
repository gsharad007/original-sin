use std::fs::{self, File};

use sin_engine::Cancel;

use super::*;
use crate::tests::rewritten::rewrite;
use crate::tests::{places, run, write};

#[cfg(unix)]
mod shut;

/// A library and its backup, made just now.
fn backed_up() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (top, library, backup) = places();
    drop(run(&library, &backup, false));
    (top, library, backup)
}

const fn way<'a>(library: &'a Path, backup: &'a Path) -> Way<'a> {
    Way { backup, library, others: &[], scans: None }
}

fn compared(way: Way<'_>, deep: bool) -> Found {
    let found = compare(way, deep, (&Cancel::default(), &|_, _| {}));
    found.expect("compared").expect("not stopped")
}

/// Brings back files the library lacks.
fn brought(way: Way<'_>, files: &[PathBuf]) -> Summary {
    ordered(way, &Order { missing: files.to_vec(), ..Order::default() })
}

/// Brings back files in the place of the library's own.
fn replaced(way: Way<'_>, files: &[PathBuf]) -> Summary {
    ordered(way, &Order { replacing: files.to_vec(), ..Order::default() })
}

fn ordered(way: Way<'_>, order: &Order) -> Summary {
    let how: Watched<'_> = (&Cancel::default(), &|_, _| {});
    bring_back(way, (order, "2026-12-24 09-00"), how).expect("brought back")
}

fn lots(found: &Found) -> [usize; 4] {
    let [missing, damaged, changed] =
        [&found.missing, &found.damaged, &found.changed].map(|lot| lot.files.len());
    [missing, damaged, changed, found.same]
}

/// Other bytes under the same size and time, as on a disk going bad.
fn spoil(path: &Path) {
    let time = fs::metadata(path).and_then(|m| m.modified()).expect("time");
    fs::write(path, b"phoXo a").expect("spoil");
    File::options().write(true).open(path).and_then(|f| f.set_modified(time)).expect("dated");
}

#[test]
fn a_lost_library_comes_back_whole_into_an_empty_folder() {
    let (top, library, backup) = backed_up();
    let anew = top.path().join("new library");
    fs::create_dir_all(&anew).expect("folder");
    let found = compared(way(&anew, &backup), false);
    assert_eq!(lots(&found), [3, 0, 0, 0]);
    assert_eq!((found.missing.bytes, found.known), (7 + 6 + 2, true));
    let summary = brought(way(&anew, &backup), &found.missing.files);
    assert_eq!((summary.added, summary.stopped, summary.failed), (3, false, Vec::new()));
    assert_eq!(fs::read(anew.join(".original-sin/albums.json")).expect("albums"), b"{}");
    let time = |root: &Path| fs::metadata(root.join("2024/a.jpg")).and_then(|m| m.modified()).ok();
    assert_eq!(time(&anew), time(&library));
    assert_eq!(lots(&compared(way(&anew, &backup), true)), [0, 0, 0, 3]);
}

#[test]
fn only_what_is_missing_is_missing_and_what_changed_since_is_told_apart() {
    let (_top, library, backup) = backed_up();
    fs::remove_file(library.join("2024/a.jpg")).expect("lost");
    write(&library.join("2024/a.jpg.xmp"), b"<xmp rating='5'/>");
    let found = compared(way(&library, &backup), false);
    assert_eq!(found.missing.files, [PathBuf::from("2024/a.jpg")]);
    assert_eq!(found.changed.files, [PathBuf::from("2024/a.jpg.xmp")]);
    assert_eq!(found.same, 1);
    drop(brought(way(&library, &backup), &found.missing.files));
    assert_eq!(fs::read(library.join("2024/a.jpg")).expect("back"), b"photo a");
    let kept = fs::read(library.join("2024/a.jpg.xmp")).expect("kept");
    assert_eq!(kept, b"<xmp rating='5'/>", "what was not asked for stays");
}

#[test]
fn a_damaged_photo_is_found_by_reading_and_kept_aside_when_replaced() {
    let (_top, library, backup) = backed_up();
    let photo = library.join("2024/a.jpg");
    spoil(&photo);
    assert_eq!(lots(&compared(way(&library, &backup), false)), [0, 0, 0, 3]);
    let found = compared(way(&library, &backup), true);
    assert_eq!(lots(&found), [0, 1, 0, 2]);
    let summary = replaced(way(&library, &backup), &found.damaged.files);
    assert_eq!((summary.added, summary.replaced), (0, 1));
    assert_eq!(fs::read(&photo).expect("back"), b"photo a");
    let aside = library.join(KEPT_FOLDER).join("2026-12-24 09-00/2024/a.jpg");
    assert_eq!(fs::read(aside).expect("kept"), b"phoXo a");
}

#[test]
fn details_this_app_wrote_since_are_a_change_and_no_damage() {
    let (top, library, backup) = backed_up();
    let scans = top.path().join("scans");
    rewrite(&library.join("2024/a.jpg"), b"photo A", &scans);
    let way = Way { scans: Some(&scans), ..way(&library, &backup) };
    assert_eq!(lots(&compared(way, false)), [0, 0, 1, 2]);
    assert_eq!(lots(&compared(way, true)), [0, 0, 1, 2]);
}

#[test]
fn a_photo_copied_by_hand_at_another_time_is_the_same_photo() {
    let (_top, library, backup) = backed_up();
    let photo = File::options().write(true).open(library.join("2024/a.jpg")).expect("open");
    photo.set_modified(std::time::UNIX_EPOCH).expect("dated");
    assert_eq!(lots(&compared(way(&library, &backup), false)), [0, 0, 0, 3]);
}

#[test]
fn an_added_folders_files_go_home_or_into_the_library_when_it_is_not_there() {
    let (top, library, backup) = backed_up();
    let disk = top.path().join("disk/Photos");
    let place = place_in(&disk);
    write(&backup.join(&place), b"old photo");
    let others = [disk.clone()];
    let way = Way { others: &others, ..way(&library, &backup) };
    let found = compared(way, false);
    assert_eq!((found.away.as_slice(), &found.missing.files), (&others[..], &vec![place.clone()]));
    drop(brought(way, &found.missing.files));
    assert_eq!(fs::read(library.join(&place)).expect("in the library"), b"old photo");
    assert_eq!(housed(way), [(disk.join("2019/old.jpg"), place)]);
    fs::create_dir_all(&disk).expect("plugged in");
    assert_eq!(housed(way), [], "it has a home again");
    let found = compared(way, false);
    assert_eq!(found.away, Vec::<PathBuf>::new());
    drop(brought(way, &found.missing.files));
    assert_eq!(fs::read(disk.join("2019/old.jpg")).expect("home"), b"old photo");
}

/// Where the backup keeps a photo of the folder added.
fn place_in(folder: &Path) -> PathBuf {
    crate::place_of(Path::new(""), folder).join("2019/old.jpg")
}

#[test]
fn stopping_a_comparison_gives_nothing_and_stopping_a_restore_what_was_done() {
    let (_top, library, backup) = backed_up();
    let stopped = Cancel::default();
    stopped.request();
    let how: Watched<'_> = (&stopped, &|_, _| {});
    assert_eq!(compare(way(&library, &backup), false, how), Ok(None));
    let order = Order { missing: vec![PathBuf::from("2024/a.jpg")], ..Order::default() };
    let summary = bring_back(way(&library, &backup), (&order, "s"), how).expect("stopped");
    assert_eq!(summary, Summary { stopped: true, ..Summary::default() });
}

#[test]
fn a_folder_inside_the_other_is_refused_and_a_strange_one_told() {
    let (top, library, backup) = places();
    let how: Watched<'_> = (&Cancel::default(), &|_, _| {});
    let around = compare(way(&library, top.path()), false, how);
    assert!(around.is_err_and(|why| why.contains("outside the library")));
    assert!(!compared(way(&library, &backup), false).known);
}

#[test]
fn a_file_that_cannot_be_brought_back_is_listed_and_the_library_left_as_it_was() {
    let (_top, library, backup) = backed_up();
    let photo = library.join("2024/a.jpg");
    write(&library.join(KEPT_FOLDER), b"a file where the folder should be");
    write(&photo, b"newer photo");
    let summary = replaced(way(&library, &backup), &[PathBuf::from("2024/a.jpg")]);
    assert_eq!(summary.failed.len(), 1);
    assert_eq!(fs::read(&photo).expect("still there"), b"newer photo");
    let left = fs::read_dir(library.join("2024")).expect("listed").count();
    assert_eq!(left, 2, "nothing half made");
}

#[test]
fn a_file_that_came_after_the_comparison_is_left_as_it_is() {
    let (_top, library, backup) = backed_up();
    let photo = library.join("2024/a.jpg");
    fs::remove_file(&photo).expect("lost");
    let found = compared(way(&library, &backup), false);
    write(&photo, b"made since");
    let summary = brought(way(&library, &backup), &found.missing.files);
    assert_eq!((summary.added, summary.replaced), (0, 0));
    let [(file, why)] = &summary.failed[..] else { panic!("one: {summary:?}") };
    assert_eq!(file, &found.missing.files[0]);
    assert!(why.contains("left as it is"), "{why}");
    assert_eq!(fs::read(&photo).expect("read"), b"made since");
    assert!(!library.join(KEPT_FOLDER).exists(), "nor moved aside");
}
