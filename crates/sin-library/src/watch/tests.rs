use super::*;

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("folder")).expect("folder");
    fs::write(path, bytes).expect("written");
}

/// Looks until the watch answers, at most a few times, as the app would
/// every few seconds.
fn noticed(watch: &mut Watch) -> bool {
    (0..4).any(|_| watch.look())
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
    assert!(!watch.look(), "first seen: it may still be copying");
    fs::write(&b, b"b grown").expect("grown");
    assert!(!watch.look(), "still growing");
    assert!(watch.look(), "the same twice: settled");
    assert!(!noticed(&mut watch), "and only once");
}

#[test]
fn sidecars_and_hidden_folders_are_not_news() {
    let (root, mut watch) = library();
    put(&root.path().join("2024/a.jpg.xmp"), b"<x/>");
    put(&root.path().join(".original-sin/albums.json"), b"{}");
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
    let mut watch = Watch::new(std::slice::from_ref(&disk));
    assert!(!noticed(&mut watch));
    put(&disk.join("d.jpg"), b"d");
    assert!(noticed(&mut watch), "plugged in");
    fs::remove_dir_all(&disk).expect("unplugged");
    assert!(noticed(&mut watch), "unplugged");
}

#[test]
fn a_folder_listed_long_after_it_changed_is_trusted() {
    let then = sin_imaging::clock::now() - Duration::from_secs(60);
    let seen =
        Seen { modified: Some(then), listed: Some(sin_imaging::clock::now()), ..Seen::default() };
    assert!(!seen.stale(Some(then)));
    assert!(seen.stale(Some(sin_imaging::clock::now())));
    let racy = Seen { listed: Some(then), ..seen };
    assert!(racy.stale(Some(then)), "changed as it was listed");
}
