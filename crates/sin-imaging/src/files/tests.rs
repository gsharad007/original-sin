use super::*;

#[test]
fn replacing_leaves_no_partial_file_behind() {
    let folder = tempfile::tempdir().expect("temp");
    let target = folder.path().join("deep/a.xmp");
    replace(&target, b"one").expect("first");
    replace(&target, b"two").expect("second");
    assert_eq!(fs::read(&target).expect("read"), b"two");
    assert_eq!(fs::read_dir(target.parent().expect("parent")).expect("list").count(), 1);
}

/// How often a file that two save at once is read torn meanwhile.
fn torn(target: &Path, texts: &[Vec<u8>; 2]) -> usize {
    std::thread::scope(|scope| {
        for text in texts {
            scope.spawn(|| (0..200).for_each(|_| drop(replace(target, text))));
        }
        let torn = |_: &i32| fs::read(target).is_ok_and(|read| !texts.contains(&read));
        (0..2_000).filter(torn).count()
    })
}

#[test]
fn a_file_that_two_windows_save_at_once_is_never_torn() {
    let folder = tempfile::tempdir().expect("temp");
    let target = folder.path().join("albums.json");
    let texts = [vec![b'a'; 30_000], vec![b'b'; 40_000]];
    assert_eq!(torn(&target, &texts), 0);
    assert!(texts.contains(&fs::read(&target).expect("read")));
    assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 1);
}

#[test]
fn what_another_window_is_writing_is_left_to_it() {
    let folder = tempfile::tempdir().expect("temp");
    let theirs = folder.path().join(".a.xmp.partial");
    fs::write(&theirs, b"half").expect("theirs");
    for save in [replace, replace_cached] {
        save(&folder.path().join("a.xmp"), b"ours").expect("saved");
        assert_eq!(fs::read(folder.path().join("a.xmp")).expect("read"), b"ours");
        assert_eq!(fs::read(&theirs).expect("read"), b"half");
        assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 2);
    }
    fs::create_dir(folder.path().join("b.xmp")).expect("in the way");
    assert!(replace(&folder.path().join("b.xmp"), b"ours").is_err());
    assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 3, "and none of ours");
}

#[test]
fn creating_never_overwrites() {
    let folder = tempfile::tempdir().expect("temp");
    let path = folder.path().join("a.jpg");
    create_new(&path, b"first").expect("create");
    assert!(create_new(&path, b"second").is_err());
    assert_eq!(fs::read(&path).expect("read"), b"first");
}

fn write_one(folder: &Path) -> PathBuf {
    create_free(folder, "a.jpg", b"x").expect("write")
}

#[test]
fn many_writers_of_one_name_all_land() {
    let folder = tempfile::tempdir().expect("temp");
    let written = std::sync::Mutex::new(std::collections::BTreeSet::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| written.lock().expect("lock").insert(write_one(folder.path())));
        }
    });
    assert_eq!(written.into_inner().expect("lock").len(), 8);
}

#[test]
fn why_a_file_cannot_be_saved_names_no_file_the_user_never_sees() {
    let folder = tempfile::tempdir().expect("temp");
    let error = replace(&folder.path().join("a".repeat(300)), b"text").expect_err("too long");
    assert!(!error.to_string().contains("partial"), "{error}");
}

#[test]
fn a_folder_that_cannot_be_written_names_the_file() {
    let folder = tempfile::tempdir().expect("temp");
    let missing = folder.path().join("gone");
    let error = create_free(&missing, "a.jpg", b"x").expect_err("no folder");
    assert!(error.to_string().contains("a.jpg"), "{error}");
    assert_eq!(error.kind(), io::ErrorKind::NotFound, "and says why");
}

#[cfg(unix)]
#[test]
fn a_name_that_only_turns_out_to_be_taken_is_passed_over() {
    let folder = tempfile::tempdir().expect("temp");
    let link = folder.path().join("a.jpg");
    std::os::unix::fs::symlink("nowhere", &link).expect("a link to nothing");
    assert_eq!(write_one(folder.path()), folder.path().join("a (2).jpg"));
    assert_eq!(fs::read_link(&link).expect("still there"), Path::new("nowhere"));
}

#[test]
fn free_names_count_up_past_taken_ones() {
    let folder = tempfile::tempdir().expect("temp");
    let made = |name| create_free(folder.path(), name, b"x").expect("written");
    assert_eq!(made("a.jpg"), folder.path().join("a.jpg"));
    fs::create_dir(folder.path().join("a (2).jpg")).expect("a folder of that name");
    assert_eq!(made("a.jpg"), folder.path().join("a (3).jpg"));
    assert_eq!(made("README"), folder.path().join("README"));
    assert_eq!(made("README"), folder.path().join("README (2)"));
}
