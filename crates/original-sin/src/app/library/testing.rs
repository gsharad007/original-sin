//! Libraries made up for tests.

use sin_catalog::{Albums, Catalog, Entry, Meta};
use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};

use super::*;
use sin_cast::SaturatingFrom;

pub(crate) fn entry(name: &str, when: &str) -> Entry {
    let content = ContentHash::from_bytes(blake_like(name));
    let facts = Facts {
        local: LocalSecond::parse_exif(when),
        bytes: u64::saturating_from(name.len()),
        ..Facts::bare(PathBuf::from(name), kind_of(name), content)
    };
    Entry::new(facts, Meta::default())
}

/// A video by its extension, like the real scan; a photo otherwise.
fn kind_of(name: &str) -> MediaKind {
    let extension = std::path::Path::new(name).extension().and_then(|e| e.to_str());
    extension.and_then(MediaKind::from_extension).unwrap_or(MediaKind::Photo)
}

fn blake_like(name: &str) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    for (slot, byte) in bytes.iter_mut().zip(name.bytes().cycle()) {
        *slot = byte;
    }
    bytes[31] = u8::try_from(name.len()).unwrap_or(0);
    bytes
}

/// An open library of `names`, dated one day apart in 2024.
pub(crate) fn library(names: &[&str]) -> Library {
    let entries = names
        .iter()
        .enumerate()
        .map(|(at, name)| entry(name, &format!("2024:03:{:02} 10:00:00", at + 1)))
        .collect();
    opened(entries)
}

/// What opening a library finds: these entries, in these folders, and
/// nothing kept from earlier runs.
pub(crate) fn found(entries: Vec<Entry>, folders: Vec<(PathBuf, bool)>) -> load::Found {
    let catalog = Catalog::new(entries, Albums::default());
    load::Found {
        opened: sin_library::Opened {
            catalog,
            unreadable: vec![],
            folders,
            reuse: sin_engine::Reuse::default(),
            unkept: None,
        },
        ..load::Found::default()
    }
}

impl Library {
    /// Shows this catalog, as when it is read, with what is known of its
    /// photos.
    pub(crate) fn adopt(&mut self, catalog: Catalog, gazetteer: Option<Gazetteer>) {
        let read = found(Vec::new(), Vec::new());
        let known = load::Found {
            opened: sin_library::Opened { catalog, ..read.opened },
            gazetteer,
            faces: self.faces.index.clone(),
            things: self.things.clone(),
            writing: self.writing.clone(),
            qualities: self.qualities.clone(),
            points: self.points.clone(),
            ..load::Found::default()
        };
        let known = known.readied();
        self.gazetteer = known.gazetteer.or_else(|| self.gazetteer.take());
        self.show_read(known.opened.catalog, known.overview.unwrap_or_default());
    }
}

/// An open library of these entries, in no album.
pub(crate) fn opened(entries: Vec<Entry>) -> Library {
    let mut library = Library { root: Some("/lib".into()), ..Library::default() };
    library.adopt(Catalog::new(entries, Albums::default()), None);
    library
}

/// Reads the open library again and finds these in it.
pub(crate) fn read(library: &mut Library, entries: Vec<Entry>) {
    drop(library.load(load::Msg::Reload));
    let found = Box::new(Ok(found(entries, vec![])));
    drop(library.load(load::Msg::Done("/lib".into(), found)));
}

/// An open library of `names` with the `chosen` ones selected.
pub(crate) fn choosing(names: &[&str], chosen: &[&str]) -> Library {
    let mut library = library(names);
    let at = |name: &&str| library.catalog.find(std::path::Path::new(name)).expect("found");
    library.selected = chosen.iter().map(at).collect();
    library
}

/// Asserts that the photo at `path` joined the library and has the focus,
/// with nothing selected.
pub(crate) fn added_in_focus(library: &Library, path: &std::path::Path) -> usize {
    let at = library.catalog.find(path).expect("added");
    assert_eq!((library.focus, library.selected.len()), (Some(at), 0));
    at
}

/// Asserts that a video saved at `path` under the library was told as
/// `what`, and the library read again.
pub(crate) fn told_saved(library: &Library, commands: &[Cmd], what: &str, path: &std::path::Path) {
    let root = library.root.as_ref().expect("a library");
    assert!(matches!(commands, [Cmd::Open { root: read, .. }] if read == root));
    let told = path.display().to_string();
    assert_eq!(library.notice, Some(format!("Saved the {what} as {told}.")));
}

/// Asserts that one photo was written, and that the first is now at `place`.
pub(crate) fn placed_one(library: &Library, commands: &[Cmd], place: sin_core::Place) {
    assert!(matches!(commands, [Cmd::Write { items, .. }] if items.len() == 1));
    assert_eq!(library.catalog.entries()[0].meta.place, Some(place));
}
