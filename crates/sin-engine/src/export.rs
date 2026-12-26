//! Which export a file of a Takeout belongs to.
//!
//! Google packs one export into many zips that share folders, a photo in
//! one and the file about it in another. Exports of several accounts hold
//! folders of the same names too, which are not the same folders.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use sin_core::sidecar_names;

use crate::source::is_zip;

/// The folder as the whole export has it, whichever part it came in: a zip
/// part, or the folder it was unpacked to, goes by its export's name, and a
/// zip of any other name counts as part of the folder it lies in.
pub(crate) fn whole(folder: &Path) -> PathBuf {
    let part = |part: Component<'_>| {
        let name = part.as_os_str();
        let stamped = name.to_str().and_then(export_name).map(PathBuf::from);
        stamped.or_else(|| (!is_zip(Path::new(name))).then(|| name.into()))
    };
    folder.components().filter_map(part).collect()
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
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_one_export_share_their_folders() {
        let parts = [
            "ann/takeout-20250429T152021Z-001.zip/Takeout/Paris",
            "ann/takeout-20250429T152021Z-3-002.zip/Takeout/Paris",
            "ann/Takeout-20250429T152021Z-002/Takeout/Paris",
            "ann/takeout-20250429T152021Z-001 (1).zip/Takeout/Paris",
        ];
        for part in parts {
            assert_eq!(
                whole(Path::new(part)),
                Path::new("ann/takeout-20250429t152021z/Takeout/Paris")
            );
        }
        assert_eq!(whole(Path::new("ann/part 1.zip/Takeout")), Path::new("ann/Takeout"));
    }

    #[test]
    fn exports_of_other_times_or_folders_do_not() {
        let whole = |folder: &str| whole(Path::new(folder));
        assert_ne!(
            whole("takeout-20250429T152021Z-001.zip/Takeout"),
            whole("takeout-20250430T152021Z-001.zip/Takeout")
        );
        assert_ne!(whole("ann/part.zip/Takeout"), whole("ben/part.zip/Takeout"));
        for plain in [
            "takeout-001",
            "takeout-20250429T152021",
            "takeout-20250429x152021Z-1",
            "takeout-20250429T152021Zoo",
        ] {
            assert_eq!(whole(plain), Path::new(plain), "no export's name");
        }
    }

    #[test]
    fn the_zips_of_one_export_are_counted() {
        let folder = tempfile::tempdir().expect("temp");
        let names = [
            "takeout-20250429T152021Z-001.zip",
            "takeout-20250429T152021Z-002.zip",
            "takeout-20250430T152021Z-001.zip",
            "takeout-20250429T152021Z-003.txt",
            "photos.zip",
        ];
        for name in names {
            std::fs::write(folder.path().join(name), b"").expect("write");
        }
        let counted = names.map(|name| zips_of_export(&folder.path().join(name)));
        assert_eq!(counted, [2, 2, 1, 1, 1]);
        assert_eq!(zips_of_export(&folder.path().join("no/takeout-20250429T152021Z-1.zip")), 1);
    }

    #[test]
    fn a_folders_export_is_the_nearest_above_it() {
        let export = |folder| export_of(Path::new(folder));
        assert_eq!(
            export("Takeout/ann/Takeout/Google Photos/Paris"),
            Path::new("Takeout/ann/Takeout")
        );
        assert_eq!(
            export("takeout-20250429t152021z/Photos"),
            Path::new("takeout-20250429t152021z")
        );
        assert_eq!(export("Photos/Paris"), Path::new(""));
    }
}
