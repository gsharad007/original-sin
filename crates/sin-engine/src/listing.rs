use std::path::{Path, PathBuf};

use sin_core::{MediaKind, UtcSecond};
use walkdir::{DirEntry, WalkDir};

use crate::export::{Sidecars, whole};
use crate::source::{Archive, inner_name, is_zip, open_archive};
use crate::unreadable::Unreadable;

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub relative: PathBuf,
    pub kind: MediaKind,
    /// Its folder in the whole export, as [`whole`] gives it.
    pub folder: PathBuf,
    pub bytes: u64,
    pub modified: Option<UtcSecond>,
    pub crc: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub media: Vec<Item>,
    pub sidecars: Sidecars,
    pub unreadable: Vec<Unreadable>,
}

pub(crate) fn list(root: &Path) -> Listing {
    if root.is_file() {
        return Listing::default().with_archive(root, root, Path::new(""));
    }
    listed(root, WalkDir::new(root).sort_by_file_name().into_iter())
}

/// Only these files under `root`, by their paths from it.
pub(crate) fn these(root: &Path, files: &[PathBuf]) -> Listing {
    listed(root, files.iter().flat_map(|file| WalkDir::new(root.join(file)).max_depth(0)))
}

fn listed(root: &Path, entries: impl Iterator<Item = walkdir::Result<DirEntry>>) -> Listing {
    entries.fold(Listing::default(), |mut found, entry| {
        found.add(root, entry);
        found
    })
}

impl Listing {
    fn add(&mut self, root: &Path, entry: walkdir::Result<DirEntry>) {
        match entry {
            Ok(entry) if entry.file_type().is_file() => self.take(root, &entry),
            Ok(_) => {}
            Err(error) => {
                let place = error.path().unwrap_or(root);
                self.unreadable.push(Unreadable::new(place, &error));
            }
        }
    }

    fn take(&mut self, root: &Path, entry: &DirEntry) {
        let path = entry.path();
        let Ok(relative) = path.strip_prefix(root) else { return };
        if is_zip(path) {
            *self = std::mem::take(self).with_archive(path, root, relative);
            return;
        }
        let metadata = entry.metadata().ok();
        let bytes = metadata.as_ref().map_or(0, std::fs::Metadata::len);
        let modified = metadata
            .and_then(|found| found.modified().ok())
            .map(|stamp| UtcSecond::from_unix(crate::clock::unix_seconds(stamp)));
        self.sort_out(relative, (bytes, modified, 0));
    }

    fn sort_out(&mut self, relative: &Path, (bytes, modified, crc): (u64, Option<UtcSecond>, u32)) {
        let folder = whole(folder_of(relative));
        let extension = relative.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let relative = relative.to_path_buf();
        if extension.eq_ignore_ascii_case("json") {
            self.sidecars.add(&folder, relative);
        } else if let Some(kind) = MediaKind::from_extension(extension) {
            self.media.push(Item { relative, kind, folder, bytes, modified, crc });
        }
    }

    fn with_archive(mut self, archive: &Path, root: &Path, relative: &Path) -> Self {
        let prefix = if archive == root { Path::new("") } else { relative };
        match open_archive(archive) {
            Ok(mut handle) => self.take_entries(&mut handle, (archive, prefix)),
            Err(error) => self.unreadable.push(Unreadable::new(archive, &error)),
        }
        self
    }

    fn take_entries(&mut self, handle: &mut Archive, (archive, prefix): (&Path, &Path)) {
        for index in 0..handle.len() {
            let taken = match handle.by_index_raw(index) {
                Ok(entry) => self.take_entry(&entry, prefix),
                Err(error) => Err(format!("file {} in it: {error}", index + 1)),
            };
            self.unreadable.extend(taken.err().map(|why| Unreadable::new(archive, &why)));
        }
    }

    /// Lists a file of a zip, or says why it cannot be.
    fn take_entry<R: std::io::Read>(
        &mut self,
        entry: &zip::read::ZipFile<'_, R>,
        prefix: &Path,
    ) -> Result<(), String> {
        let name = entry.name().map_err(|error| error.to_string())?;
        if entry.is_dir() || name.starts_with("__MACOSX") {
            return Ok(());
        }
        let inner =
            inner_name(&name).ok_or_else(|| format!("{name:?} in it is no place within a zip"))?;
        let modified = entry.last_modified().and_then(|d| {
            UtcSecond::from_civil(
                i32::from(d.year()),
                d.month(),
                d.day(),
                (d.hour(), d.minute(), d.second()),
            )
        });
        let stats = (entry.size(), modified, entry.crc32());
        self.sort_out(&prefix.join(inner), stats);
        Ok(())
    }

    pub(crate) fn sidecar_of(&self, item: &Item) -> Option<PathBuf> {
        let name = item.relative.file_name()?.to_string_lossy();
        self.sidecars.about(&item.folder, &name).map(Path::to_path_buf)
    }

    /// The photos and videos that hold nothing, each told of as unreadable.
    pub(crate) fn empty(&self, root: &Path) -> Vec<Unreadable> {
        let empty = self.media.iter().filter(|item| item.bytes == 0);
        empty.map(|item| Unreadable::new(root.join(&item.relative), &"it is empty")).collect()
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new(""))
}
