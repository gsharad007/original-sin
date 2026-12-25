//! Keeps what the user chose for the files of an import, so that going
//! through a large one can be done in several sittings.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{Choice, ContentHash, Decisions, Facts};

/// What was chosen for one file, and what the file held then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// Where the file is, within the Takeout.
    pub path: PathBuf,
    /// The hash of its bytes.
    pub content: ContentHash,
    /// What was chosen.
    pub choice: Choice,
}

#[derive(Serialize, Deserialize)]
struct Record {
    path: String,
    content: [u8; 32],
    is_copied: bool,
}

/// The file in `folder` that keeps the choices for this library and Takeout.
fn file_for(folder: &Path, (library, takeout): (&Path, &Path)) -> PathBuf {
    let both = format!("{}\n{}", library.display(), takeout.display());
    let name = blake3::hash(both.as_bytes()).to_hex();
    folder.join(format!("{}.choices", name.get(..16).unwrap_or(&name)))
}

/// Keeps the choices made for this library and Takeout, in place of those
/// kept before.
///
/// # Errors
///
/// Fails when they cannot be written.
pub fn keep_choices(folder: &Path, merged: (&Path, &Path), choices: &[Chosen]) -> io::Result<()> {
    let record = |chosen: &Chosen| Record {
        path: chosen.path.to_string_lossy().into_owned(),
        content: *chosen.content.as_bytes(),
        is_copied: chosen.choice == Choice::ImportTakeout,
    };
    let records: Vec<Record> = choices.iter().map(record).collect();
    let bytes = postcard::to_stdvec(&records).map_err(io::Error::other)?;
    crate::whole::write(&file_for(folder, merged), &bytes)
}

/// The choices kept for this library and Takeout, of the files that still
/// hold what they did.
#[must_use]
pub fn kept_choices(folder: &Path, merged: (&Path, &Path), takeout: &[Facts]) -> Decisions {
    let bytes = std::fs::read(file_for(folder, merged)).unwrap_or_default();
    let records: Vec<Record> = postcard::from_bytes(&bytes).unwrap_or_default();
    let held: HashMap<&Path, ContentHash> =
        takeout.iter().map(|facts| (facts.path(), facts.content)).collect();
    let is_same = |record: &Record| {
        held.get(Path::new(&record.path)) == Some(&ContentHash::from_bytes(record.content))
    };
    records.into_iter().filter(is_same).map(chosen).collect()
}

fn chosen(record: Record) -> (PathBuf, Choice) {
    let choice = if record.is_copied { Choice::ImportTakeout } else { Choice::KeepOriginal };
    (record.path.into(), choice)
}

#[cfg(test)]
mod tests {
    use sin_core::MediaKind;

    use super::*;

    fn facts(name: &str, label: u8) -> Facts {
        Facts::bare(name.into(), MediaKind::Photo, ContentHash::from_bytes([label; 32]))
    }

    #[test]
    fn choices_come_back_for_the_files_that_are_still_the_same() {
        let folder = tempfile::tempdir().expect("temp");
        let merged = (Path::new("/lib"), Path::new("/export"));
        let files = [facts("a.jpg", 1), facts("b.jpg", 2), facts("c.jpg", 3)];
        let choices = [Choice::KeepOriginal, Choice::ImportTakeout, Choice::ImportTakeout];
        let chosen: Vec<Chosen> = files
            .iter()
            .zip(choices)
            .map(|(facts, choice)| Chosen {
                path: facts.path.clone(),
                content: facts.content,
                choice,
            })
            .collect();
        assert!(kept_choices(folder.path(), merged, &files).is_empty());
        keep_choices(&folder.path().join("scans"), merged, &chosen).expect("kept");
        let now = [facts("a.jpg", 1), facts("b.jpg", 9), facts("c.jpg", 3)];
        let found = |merged| kept_choices(&folder.path().join("scans"), merged, &now);
        let expected = [("a.jpg".into(), choices[0]), ("c.jpg".into(), choices[2])];
        assert_eq!(found(merged), Decisions::from(expected));
        assert!(found((merged.1, merged.0)).is_empty(), "another import has its own");
    }
}
