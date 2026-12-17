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
