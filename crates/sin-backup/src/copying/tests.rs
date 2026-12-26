use std::fs::File;
use std::time::UNIX_EPOCH;

use super::*;
use crate::tests::write;

const NO: &str = "no room";

/// A folder with a new file, the old one it is to take the place of, and
/// where that is kept.
fn three() -> (tempfile::TempDir, [PathBuf; 3], Unfinished) {
    let top = tempfile::tempdir().expect("temp");
    let paths = ["new.jpg", "to/old.jpg", "kept/old.jpg"].map(|name| top.path().join(name));
    write(&paths[0], b"newer");
    write(&paths[1], b"old");
    let unfinished = Unfinished::begun(top.path(), &top.path().join("own"));
    (top, paths, unfinished)
}

fn holds(path: &Path) -> Vec<u8> {
    fs::read(path).expect("read")
}

#[test]
fn a_changed_file_takes_its_place_and_the_earlier_one_is_kept() {
    let (_top, [new, old, kept], unfinished) = three();
    let done = renew((&new, &old), (false, &unfinished), || kept.clone());
    assert_eq!(done, Ok(Done::Replaced));
    assert_eq!((holds(&old), holds(&kept)), (b"newer".to_vec(), b"old".to_vec()));
    let again = renew((&new, &old), (true, &unfinished), || panic!("nothing to keep"));
    assert_eq!(again, Ok(Done::Unchanged));
}

#[test]
fn an_earlier_copy_comes_back_when_the_new_one_cannot_take_its_place() {
    let (top, [_, old, kept], unfinished) = three();
    let why = replace(&top.path().join("gone"), (&old, &kept), &unfinished);
    assert!(why.is_err_and(|why| !why.contains("put back")));
    assert_eq!(holds(&old), b"old");
    assert!(!kept.exists());
}

#[test]
fn a_copy_that_cannot_be_put_back_is_said_to_be_where_it_is() {
    let (_top, [new, old, kept], unfinished) = three();
    set_aside((&old, &kept), &unfinished).expect("aside");
    write(&old, b"another's");
    let why = put_back((&kept, &old), &unfinished, &NO);
    assert!(why.starts_with(NO) && why.contains("could not be put back"), "{why}");
    assert!(why.ends_with(&kept.display().to_string()), "{why}");
    assert_eq!((holds(&old), holds(&kept)), (b"another's".to_vec(), b"old".to_vec()));
    assert_eq!(holds(&new), b"newer");
}

#[test]
fn a_file_there_already_is_never_written_over() {
    let (_top, [new, old, kept], unfinished) = three();
    assert_eq!(add((&new, &old), &unfinished), Err(APPEARED.to_owned()));
    write(&kept, b"an even older one");
    assert!(set_aside((&old, &kept), &unfinished).is_err());
    assert_eq!((holds(&old), holds(&kept)), (b"old".to_vec(), b"an even older one".to_vec()));
}

#[test]
fn a_copy_that_fails_part_way_leaves_nothing() {
    let (top, [_, old, kept], unfinished) = three();
    let folder = top.path().join("a folder");
    fs::create_dir_all(&folder).expect("made");
    assert!(renew((&folder, &old), (false, &unfinished), || kept.clone()).is_err());
    assert_eq!(holds(&old), b"old");
    assert_eq!(fs::read_dir(top.path().join("to")).expect("listed").count(), 1);
}

#[test]
fn times_compare_loosely() {
    let folder = tempfile::tempdir().expect("temp");
    let file = |seconds| {
        let path = folder.path().join("t");
        let made = File::create(&path).expect("file");
        made.set_modified(UNIX_EPOCH + Duration::from_secs(seconds)).expect("time");
        fs::metadata(&path).expect("facts")
    };
    let (early, late, later) = (file(1000), file(1001), file(1010));
    assert!(same_file(&early, &late) && !same_file(&early, &later));
}

#[test]
fn a_file_that_comes_while_the_copy_is_made_is_told_of_as_one() {
    let why = |kind: io::ErrorKind| not_placed(&kind.into());
    assert_eq!(why(io::ErrorKind::AlreadyExists), APPEARED);
    assert_ne!(why(io::ErrorKind::PermissionDenied), APPEARED);
}
