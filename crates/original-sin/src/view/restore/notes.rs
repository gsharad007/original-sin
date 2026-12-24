//! What to know about a backup before bringing anything back from it.

use sin_backup::{Found, KEPT_FOLDER, OTHER_FOLDERS};

use crate::app::library::backup::files;

/// All there is to know, what matters most first.
pub(super) fn all(found: &Found) -> Vec<String> {
    let told = [strange(found), away(found), deleted(found), bad(found), unread(found)];
    told.into_iter().flatten().chain([format!("{KEPT} {KEPT_FOLDER} in the library.")]).collect()
}

const KEPT: &str = "Nothing is overwritten: a file that is replaced is kept in";

fn strange(found: &Found) -> Option<String> {
    const STRANGE: &str =
        "This does not look like a backup made by this app. Is it the right folder?";
    (!found.known).then(|| STRANGE.to_owned())
}

fn away(found: &Found) -> Option<String> {
    let folders: Vec<_> = found.away.iter().map(|path| path.display().to_string()).collect();
    let folders = Some(folders.join(", ")).filter(|folders| !folders.is_empty())?;
    Some(format!(
        "Not there now: {folders}. To put its photos back there, plug the disk in and choose the \
            backup again. Otherwise they go in {OTHER_FOLDERS} in the library."
    ))
}

/// Said of a library that is still there, not of an empty folder.
fn deleted(found: &Found) -> Option<String> {
    const DELETED: &str = "Missing files can include ones you deleted on purpose.";
    (found.same > 0 && !found.missing.files.is_empty()).then(|| DELETED.to_owned())
}

fn bad(found: &Found) -> Option<String> {
    const BAD: &str = "Of each damaged file one copy went bad, which may be the backup's.";
    (!found.damaged.files.is_empty()).then(|| BAD.to_owned())
}

fn unread(found: &Found) -> Option<String> {
    let count = Some(found.unread.len()).filter(|&count| count > 0).map(files)?;
    Some(format!("{count} could not be read or compared, and would be left out."))
}
