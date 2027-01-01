//! A zip of an export and what its files are called, by which each can be
//! found at once.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use zip::ZipArchive;

use crate::source::inner_name;
use crate::window::Window;

const HIDDEN: &str = "files in it have the very same name, and only the last of each can be read";

/// An open zip.
#[derive(Debug)]
pub(crate) struct Zip {
    pub handle: ZipArchive<Window>,
    /// Where the file of each name is.
    places: Arc<Places>,
    /// What cannot be read of it, and why.
    pub unreachable: Vec<String>,
}

type Places = HashMap<String, usize>;

impl Zip {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let handle = ZipArchive::new(Window::on(path)).map_err(io::Error::other)?;
        let raw = |at| Some((at, handle.name_for_index(at)?.ok()?.into_owned()));
        let (places, misplaced) = named((0..handle.len()).filter_map(raw));
        let misplaced = misplaced.iter().map(|name| format!("{name:?} in it is no place in a zip"));
        let hidden = handle.has_duplicate_names().then(|| HIDDEN.to_owned());
        let unreachable = misplaced.chain(hidden).collect();
        Ok(Self { handle, places: Arc::new(places), unreachable })
    }

    /// The same zip for another to read, without taking it apart again.
    fn another(&self) -> Self {
        let places = Arc::clone(&self.places);
        Self { handle: self.handle.clone(), places, unreachable: vec![] }
    }

    pub(crate) fn place(&self, name: &str) -> Option<usize> {
        self.places.get(name).copied()
    }

    /// The name of each file and where it is, in the zip's own order.
    pub(crate) fn files(&self) -> Vec<(String, usize)> {
        let files = self.places.iter().map(|(name, at)| (name.clone(), *at));
        let mut files: Vec<_> = files.collect();
        files.sort_unstable_by_key(|(_, at)| *at);
        files
    }
}

/// The zips open in one piece of work, shared by all its threads: a large one
/// takes long to take apart.
#[derive(Clone, Debug, Default)]
pub(crate) struct Archives(Arc<Mutex<BTreeMap<PathBuf, Zip>>>);

impl Archives {
    pub(crate) fn keep(&self, path: &Path, zip: Zip) {
        let mut zips = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        zips.insert(path.to_path_buf(), zip);
    }

    /// The zip at `path` for one thread to read.
    pub(crate) fn zip(&self, path: &Path) -> io::Result<Zip> {
        let mut zips = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(zip) = zips.get(path) {
            return Ok(zip.another());
        }
        let zip = Zip::open(path)?;
        Ok(zips.entry(path.to_path_buf()).or_insert(zip).another())
    }
}

/// The files by their names as [`inner_name`] gives them, and the names it
/// gives none for. Where a zip writes one name in several ways for files of
/// its own, the one written plainly has it, and each other is in a folder
/// of its own above all, so that every one can be read.
fn named(raw: impl Iterator<Item = (usize, String)>) -> (Places, Vec<String>) {
    let files = raw.filter(|(_, raw)| !raw.ends_with(['/', '\\']));
    let (plain, others): (Vec<_>, Vec<_>) =
        files.partition(|(_, raw)| inner_name(raw).as_ref() == Some(raw));
    let mut places: Places = plain.into_iter().map(|(at, name)| (name, at)).collect();
    let mut misplaced = Vec::new();
    for (at, raw) in others {
        match inner_name(&raw).and_then(|name| free(&places, &name)) {
            Some(name) => drop(places.insert(name, at)),
            None => misplaced.push(raw),
        }
    }
    (places, misplaced)
}

/// The name, or if another file has it that name in a folder of its own.
fn free(places: &Places, name: &str) -> Option<String> {
    let apart = (2_u32..).map(|n| format!("({n})/{name}"));
    let mut names = std::iter::once(name.to_owned()).chain(apart);
    names.find(|name| !places.contains_key(name))
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::source::Opener;

    fn placed(raw: &[&str]) -> Vec<(String, usize)> {
        let raw = raw.iter().enumerate().map(|(at, name)| (at, (*name).to_owned()));
        let mut places: Vec<_> = named(raw).0.into_iter().collect();
        places.sort_unstable_by_key(|(_, at)| *at);
        places
    }

    #[test]
    fn files_that_share_a_name_are_told_apart() {
        let raw = ["T/./a.jpg", "T\\a.jpg", "T/a.jpg", "(2)/T/a.jpg", "T/b.jpg", "T/b.jpg/"];
        let names = ["(3)/T/a.jpg", "(4)/T/a.jpg", "T/a.jpg", "(2)/T/a.jpg", "T/b.jpg"];
        let expected: Vec<_> = names.map(str::to_owned).into_iter().zip(0..).collect();
        assert_eq!(placed(&raw), expected);
    }

    #[test]
    fn a_name_with_no_place_is_told_and_takes_none() {
        let (places, misplaced) = named(std::iter::once((0, "../a.jpg".to_owned())));
        assert_eq!((places.len(), misplaced), (0, vec!["../a.jpg".to_owned()]));
    }

    #[test]
    fn every_name_of_a_large_zip_is_found_at_once() {
        let raw = (0..100_000).map(|at| (at, format!("T\\{at}.jpg")));
        let places = named(raw).0;
        assert!((0..100_000).all(|at| places.get(&format!("T/{at}.jpg")) == Some(&at)));
    }

    #[test]
    fn a_zip_taken_apart_once_is_read_without_its_list() {
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("a.zip");
        let mut writer = ZipWriter::new(File::create(&path).expect("made"));
        writer.start_file("a.jpg", SimpleFileOptions::default()).expect("begun");
        writer.write_all(b"photo").expect("written");
        let length = writer.finish().expect("whole").metadata().expect("told").len();
        let shared = Archives::default();
        shared.keep(&path, Zip::open(&path).expect("whole"));
        File::options().write(true).open(&path).expect("open").set_len(length - 1).expect("cut");
        let read = |zips: &Archives| {
            Opener::of(zips).read_all(folder.path(), Path::new("a.zip/a.jpg")).ok()
        };
        assert_eq!(read(&shared).as_deref(), Some(&b"photo"[..]));
        assert_eq!(read(&Archives::default()), None, "the end of the list is gone");
    }
}
