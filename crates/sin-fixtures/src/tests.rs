use std::ffi::OsString;
use std::path::PathBuf;

use super::in_folder;

#[test]
fn a_photo_is_found_in_the_named_folder() {
    let folder = OsString::from("photos");
    assert_eq!(in_folder(Some(folder), "a.jpg"), Some(PathBuf::from("photos").join("a.jpg")));
}

#[test]
fn without_a_folder_there_is_no_photo() {
    assert_eq!(in_folder(None, "a.jpg"), None, "nothing to look at");
}

#[cfg(unix)]
#[test]
fn a_stand_in_runs_its_body() {
    let folder = tempfile::tempdir().expect("folder");
    let script = super::stand_in(folder.path(), "ffmpeg", "echo stood in").expect("written");
    let out = std::process::Command::new(&script).output().expect("ran");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "stood in");
}

#[cfg(unix)]
#[test]
fn a_stand_in_that_cannot_be_written_says_so() {
    assert!(super::stand_in(std::path::Path::new("/no/folder"), "ffmpeg", "true").is_err());
}
