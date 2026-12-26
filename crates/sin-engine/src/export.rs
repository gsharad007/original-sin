//! Which export a file of a Takeout belongs to.
//!
//! Google packs one export into many zips that share folders, a photo in
//! one and the file about it in another. Exports of several accounts hold
//! folders of the same names too, which are not the same folders.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

use sin_core::sidecar_names;

use crate::source::is_zip;

/// The folder as the whole export has it, whichever part it came in: a zip
/// part, or the folder it was unpacked to, goes by its export's name, and a
/// zip of any other name counts as part of the folder it lies in.
pub(crate) fn whole(folder: &Path) -> PathBuf {
    let part = |part: Component<'_>| {
        let name = part.as_os_str();
        let stamped = name.to_str().and_then(export_name).map(OsString::from);
        stamped.or_else(|| (!is_zip(Path::new(name))).then(|| name.into()))
    };
    let parts: Vec<OsString> = folder.components().filter_map(part).collect();
    // WHY: put together at once, as Windows takes a part such as `c: d` for a drive by itself
    parts.join(OsStr::new("/")).into()
}

/// `takeout-20250429T152021Z` of `takeout-20250429T152021Z-001.zip`: when
/// the export was asked for, which all its parts say.
fn export_name(part: &str) -> Option<String> {
    let name = part.to_ascii_lowercase();
    let (stamp, rest) = name.strip_prefix("takeout-")?.split_at_checked(16)?;
    let is_whole = rest.is_empty() || rest.starts_with(['-', '.', ' ']);
    (is_whole && is_stamp(stamp)).then(|| format!("takeout-{stamp}"))
}

/// How many zips beside this one, itself among them, hold parts of its
/// export; one if its name says nothing of others.
#[must_use]
pub fn zips_of_export(zip: &Path) -> usize {
    let export = |path: &Path| {
        let name = path.file_name()?.to_str()?;
        export_name(name).filter(|_| is_zip(path))
    };
    let Some(mine) = export(zip) else { return 1 };
    let beside = zip.parent().and_then(|folder| std::fs::read_dir(folder).ok());
    let beside = beside.into_iter().flatten().filter_map(Result::ok);
    beside.filter(|entry| export(&entry.path()).as_ref() == Some(&mine)).count().max(1)
}

/// Whether it is a time such as `20250429t152021z`.
fn is_stamp(text: &str) -> bool {
    text.bytes().enumerate().all(|(at, byte)| match at {
        8 => byte == b't',
        15 => byte == b'z',
        _ => byte.is_ascii_digit(),
    })
}

/// The export a folder is in, as far as folders tell.
pub(crate) fn export_of(folder: &Path) -> &Path {
    let is_top = |folder: &&Path| {
        let name = folder.file_name().map(|name| name.to_string_lossy());
        name.is_some_and(|name| {
            name.eq_ignore_ascii_case("takeout") || export_name(&name).is_some()
        })
    };
    folder.ancestors().find(is_top).unwrap_or_else(|| Path::new(""))
}

/// How the name of the file of an album starts in the languages of exports:
/// `metadata.json`, `Metadaten.json`, `metagegevens.json` and the like.
const ALBUM_FILES: [&str; 7] = [
    "meta",
    "m\u{e9}ta",
    "me\u{301}ta",
    "\u{43c}\u{435}\u{442}\u{430}",
    "\u{30e1}\u{30bf}",
    "\u{5143}",
    "\u{ba54}\u{d0c0}",
];

/// Whether the file is named as that of an album, in a folder of Google
/// Photos as far as folders tell.
pub(crate) fn is_albums(folder: &Path, file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    ALBUM_FILES.iter().any(|start| name.starts_with(start)) && is_of_photos(folder)
}

/// Whether a folder within a `Takeout` is one of Google Photos: the only of
/// Google's products with photos whose folder has its name in it.
fn is_of_photos(folder: &Path) -> bool {
    let names: Vec<String> =
        folder.iter().map(|name| name.to_string_lossy().to_lowercase()).collect();
    let product = names.iter().rposition(|name| name == "takeout").map(|top| names.get(top + 1));
    product.is_none_or(|product| product.is_some_and(|name| name.contains("google")))
}

/// The files that may be about photos, by their folder in the whole export
/// and their name.
#[derive(Debug, Default)]
pub(crate) struct Sidecars(BTreeMap<PathBuf, BTreeMap<String, Vec<PathBuf>>>);

impl Sidecars {
    pub(crate) fn add(&mut self, folder: &Path, file: PathBuf) {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.0.entry(folder.to_path_buf()).or_default().entry(name).or_default().push(file);
    }

    /// The file about the photo of this name in this folder.
    pub(crate) fn about(&self, folder: &Path, name: &str) -> Option<&Path> {
        let files = self.0.get(folder)?;
        sidecar_names(name).find_map(|name| files.get(&name)?.first()).map(PathBuf::as_path)
    }

    /// Every file, with its folder in the whole export.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Path, &Path)> {
        self.0.iter().flat_map(|(folder, files)| {
            files.values().flatten().map(|file| (folder.as_path(), file.as_path()))
        })
    }
}

#[cfg(test)]
mod tests;
