//! Brings a Picasa library's stars, captions, albums, rotations and named
//! faces across by reading every `.picasa.ini` under the library.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sin_catalog::Edit;
use sin_catalog::picasa::{PicasaFolder, contacts_xml};
use walkdir::WalkDir;

/// What a Picasa library holds that this app keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PicasaImport {
    /// How many folders had a `.picasa.ini`.
    pub folders: usize,
    /// The stars, captions, rotations and faces of each photo, relative to
    /// the library.
    pub edits: Vec<(PathBuf, Vec<Edit>)>,
    /// The photos of each album, by the album's name.
    pub albums: BTreeMap<String, Vec<PathBuf>>,
}

fn is_ini(path: &Path) -> bool {
    path.file_name().is_some_and(|n| {
        n.eq_ignore_ascii_case(".picasa.ini") || n.eq_ignore_ascii_case("picasa.ini")
    })
}

/// Picasa's global contacts on Windows, if it was ever installed.
#[must_use]
pub fn default_contacts() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let file = Path::new(&local).join("Google/Picasa2/contacts/contacts.xml");
    file.is_file().then_some(file)
}

/// Reads every `.picasa.ini` below `root`, naming faces from `contacts` as
/// well as each file's own; unreadable files are skipped.
#[must_use]
pub fn read_picasa(root: &Path, contacts: Option<&Path>) -> PicasaImport {
    let global = contacts
        .and_then(|f| fs::read_to_string(f).ok())
        .map(|t| contacts_xml(&t))
        .unwrap_or_default();
    let mut found = PicasaImport::default();
    let inis = WalkDir::new(root)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file() && is_ini(e.path()));
    for ini in inis {
        let Ok(text) = fs::read_to_string(ini.path()) else { continue };
        let folder = ini
            .path()
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .unwrap_or_else(|| Path::new(""));
        found.take(folder, &PicasaFolder::parse(&text), &global);
    }
    found
}

impl PicasaImport {
    fn take(&mut self, folder: &Path, parsed: &PicasaFolder, contacts: &BTreeMap<String, String>) {
        self.folders += 1;
        for file in parsed.files.keys() {
            let edits = parsed.edits(file, contacts);
            if !edits.is_empty() {
                self.edits.push((folder.join(file), edits));
            }
        }
        for (album, members) in parsed.album_members() {
            self.albums.entry(album).or_default().extend(members.iter().map(|m| folder.join(m)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picasa_folder_is_read_with_global_contacts() {
        let root = tempfile::tempdir().expect("temp");
        fs::create_dir_all(root.path().join("2009/Beach")).expect("mkdir");
        let ini = "[.album:x]\nname=Summer\n[a.jpg]\nstar=yes\nalbums=x\nfaces=rect64(0000000080008000),c1\n[b.jpg]\nalbums=x\n";
        fs::write(root.path().join("2009/Beach/.picasa.ini"), ini).expect("write");
        fs::write(root.path().join("Picasa.ini"), "[top.jpg]\ncaption=Hello\n").expect("write");
        let contacts = root.path().join("contacts.xml");
        fs::write(&contacts, r#"<contacts><contact id="c1" name="Ada"/></contacts>"#)
            .expect("write");
        let found = read_picasa(root.path(), Some(&contacts));
        assert_eq!(found.folders, 2);
        let edited: Vec<_> = found.edits.iter().map(|(p, e)| (p.clone(), e.len())).collect();
        assert!(edited.contains(&(PathBuf::from("2009/Beach/a.jpg"), 2)));
        assert!(edited.contains(&(PathBuf::from("top.jpg"), 1)));
        assert_eq!(
            found.albums["Summer"],
            [PathBuf::from("2009/Beach/a.jpg"), PathBuf::from("2009/Beach/b.jpg")]
        );
    }

    #[test]
    fn a_library_without_picasa_yields_nothing() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(read_picasa(root.path(), None), PicasaImport::default());
        drop(default_contacts());
    }
}
