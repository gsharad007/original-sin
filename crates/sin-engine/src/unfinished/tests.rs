use super::*;

fn put(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("write");
}

#[test]
fn a_file_never_takes_the_place_of_another() {
    for publish in [publish, moved] {
        let folder = tempfile::tempdir().expect("temp");
        let (partial, target) = (folder.path().join("p"), folder.path().join("a.jpg"));
        put(&partial, b"new");
        publish(&partial, &target).expect("a free name");
        assert!(!partial.exists(), "it has one name");
        put(&partial, b"other");
        let taken = publish(&partial, &target).map_err(|why| why.kind());
        assert_eq!(taken, Err(io::ErrorKind::AlreadyExists));
        assert_eq!(fs::read(&target).expect("read"), b"new");
        assert_eq!(fs::read(&partial).expect("read"), b"other");
    }
}

#[test]
fn a_file_is_on_record_until_the_disk_with_the_record_is_gone() {
    let root = tempfile::tempdir().expect("temp");
    let own = root.path().join("own");
    let work = Unfinished::begun(root.path(), &own);
    assert!(!work.is_on_record(), "nothing is made yet");
    work.name_for(&root.path().join("a.jpg")).expect("named");
    assert!(work.is_on_record());
    fs::remove_dir_all(&own).expect("gone");
    assert!(!work.is_on_record());
}

#[test]
fn a_file_that_cannot_be_moved_leaves_nothing_at_its_name() {
    let folder = tempfile::tempdir().expect("temp");
    let target = folder.path().join("a.jpg");
    assert!(moved(&folder.path().join("none"), &target).is_err());
    assert!(!target.exists());
}

/// A folder where work was cut off long ago as it made a file, and the
/// record of it and that file.
fn cut_off() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().expect("temp");
    let work = Unfinished::begun(root.path(), &root.path().join("own"));
    let left = work.name_for(&root.path().join("a.jpg")).expect("named");
    put(&left, b"half");
    let record = work.record.clone();
    let said = fs::read(&record).expect("on record");
    drop(work);
    put(&record, &said);
    crate::clock::set_modified(&record, 1_000_000_000).expect("dated");
    (root, record, left)
}

fn begin_again(root: &Path) {
    drop(Unfinished::begun(root, &root.join("own")));
}

#[test]
fn only_what_is_on_record_is_cleared_however_much_a_name_looks_like_one() {
    let (root, record, left) = cut_off();
    let token = parts_of(&left).expect("a token").0;
    let others = [
        ".old.jpg.7.original-sin-partial".to_owned(),
        "mine.original-sin-partial".to_owned(),
        named(token, 9),
        named(&"0".repeat(32), 1),
        "a.jpg".to_owned(),
    ];
    let others = others.map(|name| root.path().join(name));
    for other in &others {
        put(other, b"someone's");
        crate::clock::set_modified(other, 1_000_000_000).expect("dated");
    }
    begin_again(root.path());
    assert!(!left.exists() && !record.exists());
    assert!(others.iter().all(|other| other.exists()));
}

#[test]
fn what_other_work_makes_now_stays() {
    let (root, record, left) = cut_off();
    let now = crate::clock::now() - Duration::from_hours(23);
    let file = File::options().write(true).open(&record).expect("open");
    file.set_modified(now).expect("dated");
    begin_again(root.path());
    assert!(left.exists() && record.exists());
}

#[test]
fn a_record_that_names_another_file_clears_only_itself() {
    let (root, record, left) = cut_off();
    let photo = root.path().join("a.jpg");
    put(&photo, b"mine");
    for said in ["a.jpg".to_owned(), named(&"0".repeat(32), 1)] {
        put(&record, said.as_bytes());
        put(&root.path().join(&said), b"mine");
        crate::clock::set_modified(&record, 1_000_000_000).expect("dated");
        begin_again(root.path());
        assert!(!record.exists() && root.path().join(said).exists());
    }
    assert!(left.exists());
}

#[test]
fn each_file_has_a_name_of_its_own_and_ended_work_no_record() {
    let root = tempfile::tempdir().expect("temp");
    let begun = || Unfinished::begun(root.path(), &root.path().join("own"));
    let (one, other) = (begun(), begun());
    let target = root.path().join("sub/a.jpg");
    let names = [&one, &one, &other].map(|work| work.name_for(&target).expect("named"));
    assert!(names[0] != names[1] && names[1] != names[2]);
    let counts = names.each_ref().map(|name| parts_of(name).map(|(_, count)| count));
    assert_eq!(counts, [Some(1), Some(2), Some(1)], "none is the record's own");
    assert!(names.iter().all(|name| is_unfinished(name) && name.parent() == target.parent()));
    assert!(one.record.exists() && is_unfinished(&one.record));
    let record = one.record.clone();
    drop(one);
    assert!(!record.exists() && other.record.exists());
}

#[test]
fn a_name_only_like_that_of_an_unfinished_file_is_none() {
    let token = "0a".repeat(16);
    assert!(is_unfinished(Path::new(&format!("x/.{token}-12.original-sin-partial"))));
    let others = [
        format!("{token}-1.original-sin-partial"),
        format!(".{token}-x.original-sin-partial"),
        format!(".{token}1-1.original-sin-partial"),
        format!(".{}-1.original-sin-partial", "0g".repeat(16)),
        format!(".{token}-1original-sin-partial"),
        "b.jpg.partial-backup".to_owned(),
    ];
    assert!(others.iter().all(|name| !is_unfinished(Path::new(name))));
}
