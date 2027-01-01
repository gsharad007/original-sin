//! What copies are named.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::days::Days;
use super::groups::is_clip_of;
use super::portable::portable;
use super::{CopyJob, Item};
use crate::facts::{Facts, MediaKind, before_trash};
use crate::layout::Layout;

/// Gives copies names that no other file has.
pub(super) struct Naming {
    pub layout: Layout,
    pub days: Days,
    pub taken: HashSet<String>,
}

impl Naming {
    pub(super) fn name<'a>(
        &mut self,
        items: impl Iterator<Item = &'a mut Item>,
        facts: &HashMap<&OsStr, &Facts>,
    ) {
        for item in items {
            item.copy = facts.get(item.path.as_os_str()).map(|facts| job(facts, self.place(facts)));
        }
    }

    /// Names the copy of a file that may stand in for another: the same for
    /// the same bytes, and one of its own for a clip.
    pub(super) fn name_stand_in(
        &mut self,
        (items, facts): (&mut [Item], &HashMap<&OsStr, &Facts>),
        (at, judged): (usize, usize),
    ) {
        let first = items.get(judged).cloned();
        let Some((item, first)) = items.get_mut(at).zip(first) else { return };
        let same = first.copy.filter(|_| !is_clip_of(&item.path, &first.path)).map(|copy| copy.to);
        let told = facts.get(item.path.as_os_str());
        item.copy = told.map(|facts| job(facts, same.unwrap_or_else(|| self.place(facts))));
    }

    /// Where a copy of the file goes, by a name no other has.
    pub(super) fn place(&mut self, facts: &Facts) -> PathBuf {
        let wanted =
            self.days.place(self.layout, facts.calendar_date()).join(playable(facts.path()));
        let to = unique_destination(wanted, |name| self.taken.contains(name));
        self.taken.insert(name_key(&to));
        to
    }
}

pub(super) fn job(facts: &Facts, to: PathBuf) -> CopyJob {
    let google = facts.google.as_deref();
    CopyJob {
        from: facts.path.clone(),
        to,
        stamp: facts.stamp(),
        taken: facts.taken_utc().or(facts.named),
        clock: facts.local,
        content: facts.content,
        bytes: facts.bytes,
        place: google.and_then(|google| google.place),
        caption: google.and_then(|google| google.caption.clone()),
    }
}

/// The file's name as every system allows it, as it was before a phone put it
/// in its bin, with one that programs know after that of a motion photo's
/// clip.
fn playable(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default();
    let before = name.to_str().and_then(before_trash).map(OsStr::new);
    let mut name = before.unwrap_or(name).to_os_string();
    let extension = path.extension().and_then(|extension| extension.to_str());
    name.push(if extension.is_some_and(MediaKind::is_clip) { ".mp4" } else { "" });
    portable(name).into()
}

pub(super) fn name_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn unique_destination(wanted: PathBuf, taken: impl Fn(&str) -> bool) -> PathBuf {
    let stem = wanted.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension =
        wanted.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let numbered = (1..).map(|n| wanted.with_file_name(format!("{stem}_{n}{extension}")));
    std::iter::once(wanted.clone())
        .chain(numbered)
        .find(|candidate| !taken(&name_key(candidate)))
        .unwrap_or(wanted)
}
