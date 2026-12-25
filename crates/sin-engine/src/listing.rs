use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sin_core::{MediaKind, UtcSecond};
use walkdir::{DirEntry, WalkDir};

use crate::source::{Archive, is_zip, open_archive};
use crate::unreadable::Unreadable;

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub relative: PathBuf,
    pub kind: MediaKind,
    pub folder: PathBuf,
    pub bytes: u64,
    pub modified: Option<UtcSecond>,
    pub crc: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub media: Vec<Item>,
    pub sidecars: BTreeMap<PathBuf, Vec<(String, PathBuf)>>,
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
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let metadata = entry.metadata().ok();
        let bytes = metadata.as_ref().map_or(0, std::fs::Metadata::len);
        let modified = metadata
            .and_then(|found| found.modified().ok())
            .map(|stamp| UtcSecond::from_unix(crate::clock::unix_seconds(stamp)));
        self.sort_out(relative, folder_of(relative), extension, (bytes, modified, 0));
    }

    fn sort_out(
        &mut self,
        relative: &Path,
        folder: &Path,
        extension: &str,
        (bytes, modified, crc): (u64, Option<UtcSecond>, u32),
    ) {
        if extension.eq_ignore_ascii_case("json") {
            let name = relative.file_name().map(|n| n.to_string_lossy().into_owned());
            self.sidecars
                .entry(folder.to_path_buf())
                .or_default()
                .extend(name.map(|name| (name, relative.to_path_buf())));
        } else if let Some(kind) = MediaKind::from_extension(extension) {
            let item = Item {
                relative: relative.to_path_buf(),
                kind,
                folder: folder.to_path_buf(),
                bytes,
                modified,
                crc,
            };
            self.media.push(item);
        }
    }

    fn with_archive(mut self, archive: &Path, root: &Path, relative: &Path) -> Self {
        let prefix = if archive == root { Path::new("") } else { relative };
        match open_archive(archive) {
            Ok(mut handle) => self.take_entries(&mut handle, prefix),
            Err(error) => self.unreadable.push(Unreadable::new(archive, &error)),
        }
        self
    }

    fn take_entries(&mut self, handle: &mut Archive, prefix: &Path) {
        for index in 0..handle.len() {
            if let Ok(entry) = handle.by_index_raw(index) {
                self.take_entry(&entry, prefix);
            }
        }
    }

    fn take_entry<R: std::io::Read>(&mut self, entry: &zip::read::ZipFile<'_, R>, prefix: &Path) {
        let Some(inner) = entry.enclosed_name().filter(|_| !entry.is_dir()) else { return };
        if inner.starts_with("__MACOSX") {
            return;
        }
        let extension = inner.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let modified = entry.last_modified().and_then(|d| {
            UtcSecond::from_civil(
                i32::from(d.year()),
                d.month(),
                d.day(),
                (d.hour(), d.minute(), d.second()),
            )
        });
        let stats = (entry.size(), modified, entry.crc32());
        self.sort_out(&prefix.join(&inner), folder_of(&inner), extension, stats);
    }

    pub(crate) fn sidecar_of(&self, item: &Item) -> Option<PathBuf> {
        let name = item.relative.file_name()?.to_string_lossy();
        self.sidecars
            .get(&item.folder)?
            .iter()
            .find(|(json, _)| sin_core::is_sidecar_for(&name, json))
            .map(|(_, path)| path.clone())
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new(""))
}
