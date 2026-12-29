use std::slice;
use std::time::Duration;

use super::seen::{RACY, is_said};
use super::*;
use crate::sidecar::ALBUMS;

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("folder")).expect("folder");
    fs::write(path, bytes).expect("written");
}

/// Looks until the watch answers, at most a few times, as the app would
/// every few seconds.
fn noticed(watch: &mut Watch) -> bool {
    (0..4).any(|_| watch.look().photos)
}

fn library() -> (tempfile::TempDir, Watch) {
    let root = tempfile::tempdir().expect("temp");
    put(&root.path().join("2024/a.jpg"), b"a");
    let watch = Watch::new(&[root.path().to_path_buf()]);
    (root, watch)
}

#[test]
fn photos_already_there_are_not_news() {
    let (_root, mut watch) = library();
    assert!(!noticed(&mut watch));
}

#[test]
fn a_new_photo_is_noticed_once_its_file_settles() {
    let (root, mut watch) = library();
    let b = root.path().join("2024/b.jpg");
    put(&b, b"b");
    assert!(!watch.look().photos, "first seen: it may still be copying");
    fs::write(&b, b"b grown").expect("grown");
    assert!(!watch.look().photos, "still growing");
    assert!(watch.look().photos, "the same twice: settled");
    assert!(!noticed(&mut watch), "and only once");
}

#[test]
fn other_files_and_hidden_folders_are_not_news() {
    let (root, mut watch) = library();
    put(&root.path().join("2024/a.txt"), b"a");
    put(&root.path().join(".original-sin/kept/b.jpg"), b"b");
    put(&root.path().join(".hidden/c.jpg"), b"c");
    assert!(!noticed(&mut watch));
}

#[test]
fn photos_and_folders_taken_away_are_noticed() {
    let (root, mut watch) = library();
    put(&root.path().join("2025/deep/c.jpg"), b"c");
    assert!(noticed(&mut watch), "a new folder with a photo deep inside");
    fs::remove_dir_all(root.path().join("2025")).expect("removed");
    assert!(noticed(&mut watch), "the folder taken away");
    fs::remove_file(root.path().join("2024/a.jpg")).expect("removed");
    assert!(noticed(&mut watch), "a photo taken away");
    fs::create_dir(root.path().join("empty")).expect("empty");
    assert!(!noticed(&mut watch), "a folder with no photos");
}

#[test]
fn a_folder_not_there_yet_is_watched_for() {
    let place = tempfile::tempdir().expect("temp");
    let disk = place.path().join("disk");
    let mut watch = Watch::new(slice::from_ref(&disk));
    assert!(!noticed(&mut watch));
    put(&disk.join("d.jpg"), b"d");
    assert!(noticed(&mut watch), "plugged in");
    fs::remove_dir_all(&disk).expect("unplugged");
    assert!(noticed(&mut watch), "unplugged");
}

/// Every sidecar told of in a few looks, each every time it was.
fn sidecars(watch: &mut Watch) -> Vec<PathBuf> {
    (0..4).flat_map(|_| watch.look().sidecars).collect()
}

/// Writes into a file without its folder's time showing it, as programs that
/// write in place do, a minute after it was made.
fn write_into(file: &Path, bytes: &[u8]) {
    fs::write(file, bytes).expect("written");
    let later = sin_imaging::clock::now() + Duration::from_secs(60);
    let open = fs::File::options().write(true).open(file).expect("open");
    open.set_modified(later).expect("dated");
}

#[test]
fn a_photo_written_over_with_as_many_bytes_is_noticed() {
    let (root, mut watch) = library();
    write_into(&root.path().join("2024/a.jpg"), b"b");
    assert!(noticed(&mut watch));
    assert!(!noticed(&mut watch), "and only once");
}

#[test]
fn a_sidecar_made_written_or_taken_away_is_told_of_once_it_settles() {
    let (root, mut watch) = library();
    let sidecar = root.path().join("2024/a.jpg.xmp");
    put(&sidecar, b"<x/>");
    assert_eq!(watch.look(), News::default(), "first seen: it may be half written");
    assert_eq!(watch.look().sidecars, slice::from_ref(&sidecar));
    assert!(sidecars(&mut watch).is_empty(), "and only once");
    write_into(&sidecar, b"<y/>");
    assert_eq!(watch.look(), News::default());
    fs::write(&sidecar, b"<y>more</y>").expect("written");
    assert_eq!(watch.look(), News::default(), "still being written");
    assert_eq!(watch.look().sidecars, slice::from_ref(&sidecar));
    fs::remove_file(&sidecar).expect("removed");
    assert_eq!(sidecars(&mut watch), [sidecar]);
    assert!(!watch.look().photos);
}

#[test]
fn albums_written_by_another_computer_are_told_of() {
    let (root, mut watch) = library();
    let albums = root.path().join(FOLDER).join(ALBUMS);
    put(&albums, b"{}");
    assert_eq!(sidecars(&mut watch), [albums]);
}

#[test]
fn every_folder_has_its_turn_and_all_are_looked_at_at_once_when_asked() {
    let root = tempfile::tempdir().expect("temp");
    let folders = ["a", "b", "c"].map(|name| root.path().join(name));
    for folder in &folders {
        put(&folder.join("p.jpg"), b"p");
    }
    let mut watch = Watch::new(&[root.path().to_path_buf()]);
    // WHY: folders as full as these are compared one a look
    for seen in watch.folders.values_mut().filter(|seen| !seen.photos.is_empty()) {
        seen.sidecars = (0..SHARE).map(|at| (at.to_string().into(), Mark::default())).collect();
    }
    let turns: Vec<PathBuf> = (0..5).flat_map(|_| watch.next_in_turn()).collect();
    let [a, b, c] = &folders;
    let top = root.path().to_path_buf();
    let own = top.join(FOLDER);
    assert_eq!(turns, [&top, &own, a, b, c, &top, &own, a, b].map(Clone::clone));
    let mut watch = Watch::new(&[top]);
    write_into(&folders[2].join("p.jpg"), b"q");
    assert!(!watch.look_everywhere().photos && watch.look_everywhere().photos);
}

#[test]
fn a_folder_is_listed_with_what_matters_in_it() {
    let root = tempfile::tempdir().expect("temp");
    let files = ["a.jpg", "b.mp4", "a.jpg.xmp", "notes.txt", "trip/c.jpg", ".hidden/d.jpg"];
    for file in files.into_iter().chain(["@eaDir/e.jpg", "$Recycle.Bin/f.jpg"]) {
        put(&root.path().join(file), b"x");
    }
    let seen = list(root.path());
    assert!(seen.photos.keys().eq(["a.jpg", "b.mp4"]) && seen.sidecars.keys().eq(["a.jpg.xmp"]));
    assert_eq!((seen.files(), seen.folders), (3, [root.path().join("trip")].into()));
    let modified = fs::metadata(root.path()).and_then(|facts| facts.modified()).ok();
    assert!(seen.modified == modified && seen.listed >= modified);
}

#[test]
fn only_sidecars_and_the_records_of_albums_say_something() {
    let said = ["a.xmp", ALBUMS, crate::sidecar::SHARES].map(|name| is_said(name.as_ref()));
    assert_eq!((said, is_said("other.json".as_ref())), ([true; 3], false));
}

#[test]
fn a_folder_is_listed_again_when_its_time_moved_or_is_too_fresh_to_trust() {
    let then = sin_imaging::clock::now();
    let listed_after =
        |gap| Seen { modified: Some(then), listed: Some(then + gap), ..Seen::default() };
    assert!(!listed_after(RACY).stale(Some(then)));
    assert!(listed_after(Duration::from_millis(2_999)).stale(Some(then)));
    assert!(listed_after(RACY).stale(Some(then + RACY)));
}

#[test]
fn the_folders_whose_time_moved_are_known() {
    let (root, mut watch) = library();
    let folder = root.path().join("2024");
    let is_at = |path: &Path| fs::metadata(path).and_then(|facts| facts.modified()).ok();
    for (path, seen) in &mut watch.folders {
        seen.modified = is_at(path);
        seen.listed = seen.modified.map(|at| at + RACY);
    }
    assert_eq!(watch.stale(), BTreeSet::new());
    watch.folders.entry(folder.clone()).or_default().modified = None;
    assert_eq!(watch.stale(), [folder].into());
}

#[test]
fn a_look_compares_its_share_of_files_and_no_more() {
    let photos = |count: usize| (0..count).map(|at| (format!("{at}.jpg").into(), Mark::default()));
    let seen = |count| Seen { photos: photos(count).collect(), ..Seen::default() };
    let folders = [("a", SHARE - 1), ("b", 1), ("c", 1)].map(|(name, n)| (name.into(), seen(n)));
    let mut watch = Watch { folders: folders.into(), ..Watch::default() };
    assert_eq!(watch.next_in_turn(), [Path::new("a"), Path::new("b")]);
    assert_eq!(watch.next_in_turn(), [Path::new("c"), Path::new("a")]);
}
