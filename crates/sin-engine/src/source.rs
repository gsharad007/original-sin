use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};

use zip::ZipArchive;

pub(crate) type Archive = ZipArchive<BufReader<File>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Located {
    File(PathBuf),
    Entry { archive: PathBuf, name: String },
}

pub(crate) fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

pub(crate) fn entry_name(inner: &Path) -> String {
    inner
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn locate(root: &Path, relative: &Path) -> Located {
    if root.is_file() && is_zip(root) {
        return Located::Entry { archive: root.to_path_buf(), name: entry_name(relative) };
    }
    let mut walked = PathBuf::new();
    let mut parts = relative.components();
    while let Some(part) = parts.next() {
        walked.push(part);
        if is_zip(&walked) && root.join(&walked).is_file() {
            let inner: PathBuf = parts.collect();
            return Located::Entry { archive: root.join(&walked), name: entry_name(&inner) };
        }
    }
    Located::File(root.join(relative))
}

pub(crate) fn open_archive(path: &Path) -> io::Result<Archive> {
    ZipArchive::new(BufReader::new(File::open(path)?)).map_err(io::Error::other)
}

#[derive(Default)]
pub(crate) struct Opener {
    archives: BTreeMap<PathBuf, Archive>,
}

impl Opener {
    pub(crate) fn read_with<T>(
        &mut self,
        root: &Path,
        relative: &Path,
        use_reader: impl FnOnce(&mut dyn Read) -> io::Result<T>,
    ) -> io::Result<T> {
        match locate(root, relative) {
            Located::File(path) => use_reader(&mut File::open(path)?),
            Located::Entry { archive, name } => {
                if !self.archives.contains_key(&archive) {
                    self.archives.insert(archive.clone(), open_archive(&archive)?);
                }
                let handle = self.archives.get_mut(&archive).ok_or(io::ErrorKind::NotFound)?;
                let mut entry = handle.by_name(&name).map_err(io::Error::other)?;
                use_reader(&mut entry)
            }
        }
    }

    pub(crate) fn read_all(&mut self, root: &Path, relative: &Path) -> io::Result<Vec<u8>> {
        self.read_with(root, relative, |reader| {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes)?;
            Ok(bytes)
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn without_archives_every_path_is_a_plain_file(parts in prop::collection::vec("[a-zA-Z0-9 _.-]{1,8}", 1..5)) {
            let root = Path::new("/definitely/not/here");
            let relative: PathBuf = parts.iter().collect();
            prop_assert_eq!(locate(root, &relative), Located::File(root.join(&relative)));
        }

        #[test]
        fn entry_names_never_escape_or_use_backslashes(parts in prop::collection::vec("[a-zA-Z0-9 _.-]{0,8}", 0..6)) {
            let name = entry_name(&parts.iter().collect::<PathBuf>());
            prop_assert!(!name.starts_with('/') && !name.contains('\\'));
            prop_assert!(!name.split('/').any(|part| part == ".."));
        }
    }

    #[test]
    fn a_plain_file_root_is_not_an_archive() {
        let folder = tempfile::tempdir().expect("temp");
        let photo = folder.path().join("photo.jpg");
        std::fs::write(&photo, b"x").expect("write");
        assert_eq!(locate(&photo, Path::new("a.jpg")), Located::File(photo.join("a.jpg")));
    }

    #[test]
    fn a_folder_named_like_a_zip_is_not_an_archive() {
        let folder = tempfile::tempdir().expect("temp");
        let root = folder.path().join("export.zip");
        std::fs::create_dir(&root).expect("dir");
        assert_eq!(locate(&root, Path::new("a.jpg")), Located::File(root.join("a.jpg")));
    }

    #[test]
    fn a_zip_root_is_always_an_archive() {
        let folder = tempfile::tempdir().expect("temp");
        let root = folder.path().join("export.zip");
        std::fs::write(&root, b"x").expect("write");
        assert_eq!(
            locate(&root, Path::new("Takeout/a.jpg")),
            Located::Entry { archive: root, name: "Takeout/a.jpg".to_owned() }
        );
    }

    #[test]
    fn a_zip_component_splits_the_path_into_archive_and_entry() {
        let folder = tempfile::tempdir().expect("temp");
        std::fs::write(folder.path().join("part-1.zip"), b"x").expect("write");
        let found = locate(folder.path(), Path::new("part-1.zip/Takeout/a.jpg"));
        assert_eq!(
            found,
            Located::Entry {
                archive: folder.path().join("part-1.zip"),
                name: "Takeout/a.jpg".to_owned()
            }
        );
    }
}
