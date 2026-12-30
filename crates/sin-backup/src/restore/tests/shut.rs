//! Folders that may not be read.

use std::os::unix::fs::PermissionsExt;

use super::*;

#[test]
fn a_folder_of_the_backup_that_may_not_be_read_is_told() {
    let (_top, library, backup) = backed_up();
    let shut = backup.join("2024");
    let allow = |mode| fs::set_permissions(&shut, fs::Permissions::from_mode(mode)).expect("set");
    allow(0o000);
    // WHY: the system's own user may read every folder
    let is_shut = fs::read_dir(&shut).is_err();
    let found = compared(way(&library, &backup), false);
    allow(0o755);
    assert_eq!(!found.unread.is_empty(), is_shut, "{found:?}");
}
