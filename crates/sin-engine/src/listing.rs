use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sin_core::{MediaKind, UtcSecond, untitled};
use walkdir::{DirEntry, WalkDir};
use zip::read::ZipFileEntry;

use crate::clock::Changed;
use crate::export::{Sidecars, whole};
use crate::source::is_zip;
use crate::unreadable::Unreadable;
use crate::zipped::{Archives, Zip};

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub relative: PathBuf,
    pub kind: MediaKind,
    /// Its folder in the whole export, as [`whole`] gives it.
    pub folder: PathBuf,
    pub bytes: u64,
    pub modified: Option<Changed>,
    pub crc: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub media: Vec<Item>,
    pub sidecars: Sidecars,
    pub unreadable: Vec<Unreadable>,
    /// The zips that were listed, still open.
    pub archives: Archives,
    namesakes: Namesakes,
}

/// The endings of the files that have no sidecar by their whole name, by
/// their folder and name without an ending.
type Namesakes = OnceLock<HashMap<PathBuf, BTreeSet<String>>>;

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

fn listed(root: &Path, entries: impl Iterator<Item = Result<DirEntry, walkdir::Error>>) -> Listing {
    entries.fold(Listing::default(), |mut found, entry| {
        found.add(root, entry);
        found
    })
}

impl Listing {
    fn add(&mut self, root: &Path, entry: Result<DirEntry, walkdir::Error>) {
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
        let bytes = metadata.as_ref().map_or(0, walkdir::Metadata::len);
        let modified = metadata.and_then(|found| found.modified().ok()).map(Changed::of);
        self.sort_out(relative, (bytes, modified, 0));
    }

    fn sort_out(&mut self, relative: &Path, (bytes, modified, crc): (u64, Option<Changed>, u32)) {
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
        match Zip::open(archive) {
            Ok(zip) => self.take_zip(zip, (archive, prefix)),
            Err(error) => self.unreadable.push(Unreadable::new(archive, &error)),
        }
        self
    }

    fn take_zip(&mut self, mut zip: Zip, (archive, prefix): (&Path, &Path)) {
        let mut failed = std::mem::take(&mut zip.unreachable);
        for (name, index) in zip.files().into_iter().filter(|(name, _)| !is_of_a_mac(name)) {
            // WHY: what the zip's own list says is enough, and looking at each file in it takes a disk that turns minutes
            match zip.handle.by_index_data(index) {
                Ok(entry) => self.take_entry(&entry, &prefix.join(&name)),
                Err(error) => failed.push(format!("{name:?} in it: {error}")),
            }
        }
        self.unreadable.extend(failed.iter().map(|why| Unreadable::new(archive, why)));
        self.archives.keep(archive, zip);
    }

    /// Lists a file of a zip.
    fn take_entry(&mut self, entry: &ZipFileEntry<'_>, relative: &Path) {
        let modified = entry.last_modified().and_then(|at| {
            let time = (at.hour(), at.minute(), at.second());
            UtcSecond::from_civil(i32::from(at.year()), at.month(), at.day(), time)
        });
        self.sort_out(relative, (entry.size(), modified.map(Changed::from_second), entry.crc32()));
    }

    pub(crate) fn sidecar_of(&self, item: &Item) -> Option<PathBuf> {
        let name = item.relative.file_name()?.to_string_lossy();
        self.sidecars.about(&item.folder, &name).map(Path::to_path_buf)
    }

    /// The file that is about this one if both were named without an ending,
    /// and no file of another ending beside it may as well be meant.
    pub(crate) fn untitled_sidecar_of(&self, item: &Item) -> Option<PathBuf> {
        let name = item.relative.file_name()?.to_string_lossy();
        let file = self.sidecars.about_untitled(&item.folder, &name)?;
        let namesakes = self.namesakes.get_or_init(|| self.namesakes());
        let endings = namesakes.get(&untitled_place(item)?)?;
        (endings.len() == 1).then(|| file.to_path_buf())
    }

    /// The file about the picture that this clip is of, where it has none of
    /// its own: Google writes one for both halves of a Live Photo, called
    /// after the picture.
    pub(crate) fn pictures_sidecar_of(&self, item: &Item) -> Option<PathBuf> {
        let name = item.relative.file_name()?.to_string_lossy();
        let mut pictures = pictures_of(&name).filter(|_| item.kind == MediaKind::Video);
        let file = pictures.find_map(|picture| self.sidecars.about(&item.folder, &picture));
        file.map(Path::to_path_buf)
    }

    fn namesakes(&self) -> HashMap<PathBuf, BTreeSet<String>> {
        let mut found = HashMap::<_, BTreeSet<_>>::new();
        for item in self.media.iter().filter(|item| self.sidecar_of(item).is_none()) {
            let ending = item.relative.extension().unwrap_or_default().to_ascii_lowercase();
            let place = untitled_place(item);
            let endings = place.map(|place| found.entry(place).or_default());
            endings.map(|endings| endings.insert(ending.to_string_lossy().into_owned()));
        }
        found
    }

    /// The photos and videos that hold nothing, each told of as unreadable.
    pub(crate) fn empty(&self, root: &Path) -> Vec<Unreadable> {
        let empty = self.media.iter().filter(|item| item.bytes == 0);
        empty.map(|item| Unreadable::new(root.join(&item.relative), &"it is empty")).collect()
    }
}

/// What the picture may be called whose clip is called this: a motion photo's
/// has one more ending, and a Live Photo's another.
fn pictures_of(clip: &str) -> impl Iterator<Item = String> {
    let stem = clip.rsplit_once('.').map_or(clip, |(stem, _)| stem);
    let live = ["HEIC", "heic", "JPG", "jpg", "JPEG", "jpeg"];
    let live = live.into_iter().map(move |ending| format!("{stem}.{ending}"));
    std::iter::once(format!("{clip}.jpg")).chain(live)
}

/// The folder and name of a file without its ending.
fn untitled_place(item: &Item) -> Option<PathBuf> {
    let name = item.relative.file_name()?.to_string_lossy();
    let (stem, number) = untitled(&name)?;
    Some(item.folder.join(format!("{stem}{number}")))
}

/// Whether a zip's file is in the folder where a Mac puts what is only its
/// own.
fn is_of_a_mac(name: &str) -> bool {
    name.split('/').next() == Some("__MACOSX")
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new(""))
}
