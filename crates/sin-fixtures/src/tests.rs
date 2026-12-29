use std::ffi::OsString;
use std::path::PathBuf;

use super::{filmed, in_folder, made_by};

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

#[test]
fn a_missing_ffmpeg_is_passed_over_only_where_it_may_be_missing() {
    let folder = tempfile::tempdir().expect("folder");
    let work = (&["-version"][..], &*folder.path().join("clip.mp4"));
    let missing = folder.path().join("ffmpeg");
    assert_eq!(made_by(&missing, work, false).ok(), Some(false));
    assert_eq!(made_by(&missing, work, true).ok(), None);
}

#[cfg(unix)]
#[test]
fn an_ffmpeg_that_fails_is_never_passed_over() {
    let folder = tempfile::tempdir().expect("folder");
    let work = (&["-i", "a"][..], &*folder.path().join("clip.mp4"));
    let makes = super::stand_in(folder.path(), "ffmpeg", "echo $@ > made").expect("written");
    assert_eq!(made_by(&makes, work, false).ok(), Some(true));
    let said = std::fs::read_to_string(folder.path().join("made")).expect("made beside the file");
    assert!(said.starts_with("-nostdin -v error -i a ") && said.ends_with("clip.mp4\n"), "{said}");
    let fails = super::stand_in(folder.path(), "ffmpeg", "exit 3").expect("written");
    assert!(made_by(&fails, work, false).is_err_and(|error| error.to_string().contains('3')));
}

#[test]
fn the_real_ffmpeg_makes_the_file_wherever_there_is_one() {
    let folder = tempfile::tempdir().expect("folder");
    let is_here = std::process::Command::new("ffmpeg").arg("-version").output().is_ok();
    let clip = folder.path().join("clip.mp4");
    let red = ["-f", "lavfi", "-i", "color=red:s=16x16:d=0.1"];
    assert_eq!(filmed(&red, &clip).ok(), Some(is_here));
    assert_eq!(clip.exists(), is_here);
}
