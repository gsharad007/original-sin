//! Keeps what the user chose for the files of an import, so that going
//! through a large one can be done in several sittings.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{Choice, ContentHash, Decisions, Facts, Judgement, Verdict};

use crate::scan::Scan;

/// What was chosen for one file, and what the file held then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// Where the file is, within the Takeout.
    pub path: PathBuf,
    /// The hash of its bytes.
    pub content: ContentHash,
    /// What was chosen.
    pub choice: Choice,
    /// The hashes of the files it may be, which it was compared with.
    pub beside: Vec<ContentHash>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    path: String,
    content: [u8; 32],
    is_copied: bool,
    beside: Vec<[u8; 32]>,
}

impl Record {
    fn of(chosen: &Chosen) -> Self {
        Self {
            path: chosen.path.to_string_lossy().into_owned(),
            content: *chosen.content.as_bytes(),
            is_copied: chosen.choice == Choice::ImportTakeout,
            beside: chosen.beside.iter().map(|content| *content.as_bytes()).collect(),
        }
    }
}

/// The file in `folder` that keeps the choices for this library and Takeout.
fn file_for(folder: &Path, (library, takeout): (&Path, &Path)) -> PathBuf {
    let both = format!("{}\n{}", library.display(), takeout.display());
    let name = blake3::hash(both.as_bytes()).to_hex();
    folder.join(format!("{}.chosen", name.get(..16).unwrap_or(&name)))
}

/// Keeps the choices made for this library and Takeout, in place of those
/// kept before.
///
/// # Errors
///
/// Fails when they cannot be written.
pub fn keep_choices(folder: &Path, merged: (&Path, &Path), choices: &[Chosen]) -> io::Result<()> {
    let records: Vec<Record> = choices.iter().map(Record::of).collect();
    let bytes = postcard::to_stdvec(&records).map_err(io::Error::other)?;
    crate::whole::write(&file_for(folder, merged), &bytes)
}

/// The choices kept for this library and Takeout, of the files that still
/// hold what they did. One left out for another file is asked about again
/// once that other is no longer there.
#[must_use]
pub fn kept_choices(folder: &Path, merged: (&Path, &Path), scan: &Scan) -> Decisions {
    let bytes = std::fs::read(file_for(folder, merged)).unwrap_or_default();
    let records: Vec<Record> = postcard::from_bytes(&bytes).unwrap_or_default();
    let there = There::of(scan);
    records.into_iter().filter(|record| there.stands(record)).map(chosen).collect()
}

/// What the files of a scan hold.
struct There<'a> {
    takeout: HashMap<&'a Path, ContentHash>,
    all: HashSet<ContentHash>,
}

impl<'a> There<'a> {
    fn of(scan: &'a Scan) -> Self {
        let held = |facts: &'a Facts| (facts.path(), facts.content);
        let all = scan.library.iter().chain(&scan.takeout).map(|facts| facts.content);
        Self { takeout: scan.takeout.iter().map(held).collect(), all: all.collect() }
    }

    /// Whether what was chosen then would be chosen now.
    fn stands(&self, record: &Record) -> bool {
        let content = self.takeout.get(Path::new(&record.path));
        let mut beside = record.beside.iter().map(|content| ContentHash::from_bytes(*content));
        content == Some(&ContentHash::from_bytes(record.content))
            && (record.is_copied || beside.all(|content| self.all.contains(&content)))
    }
}

/// The files a judged one may be, which the user compares it with.
#[must_use]
pub fn compared_with(judgement: &Judgement) -> &[PathBuf] {
    match &judgement.verdict {
        Verdict::Review { candidates, .. } => candidates,
        _ => &[],
    }
}

fn chosen(record: Record) -> (PathBuf, Choice) {
    let choice = if record.is_copied { Choice::ImportTakeout } else { Choice::KeepOriginal };
    (record.path.into(), choice)
}

#[cfg(test)]
mod tests {
    use sin_core::{Doubt, MediaKind};

    use super::*;

    fn facts(name: &str, label: u8) -> Facts {
        Facts::bare(name.into(), MediaKind::Photo, ContentHash::from_bytes([label; 32]))
    }

    /// A library and an export, and three files of it.
    fn import() -> ((&'static Path, &'static Path), [Facts; 3]) {
        let files = [facts("a.jpg", 1), facts("b.jpg", 2), facts("c.jpg", 3)];
        ((Path::new("/lib"), Path::new("/export")), files)
    }

    /// A scan that found these files, none judged.
    fn found(library: &[Facts], takeout: &[Facts]) -> Scan {
        Scan {
            library: library.to_vec(),
            takeout: takeout.to_vec(),
            judgements: Vec::new(),
            unreadable: Vec::new(),
            keepsakes: sin_core::Keepsakes::default(),
        }
    }

    fn choosing(facts: &Facts, choice: Choice, beside: &[&Facts]) -> Chosen {
        let beside = beside.iter().map(|other| other.content).collect();
        Chosen { path: facts.path.clone(), content: facts.content, choice, beside }
    }

    #[test]
    fn choices_come_back_for_the_files_that_are_still_the_same() {
        let folder = tempfile::tempdir().expect("temp");
        let scans = folder.path().join("scans");
        let (merged, files) = import();
        let choices = [Choice::KeepOriginal, Choice::ImportTakeout, Choice::ImportTakeout];
        let chosen = files.iter().zip(choices).map(|(facts, choice)| choosing(facts, choice, &[]));
        let now = found(&[], &[facts("a.jpg", 1), facts("b.jpg", 9), facts("c.jpg", 3)]);
        assert!(kept_choices(&scans, merged, &now).is_empty());
        keep_choices(&scans, merged, &chosen.collect::<Vec<_>>()).expect("kept");
        let expected = [("a.jpg".into(), choices[0]), ("c.jpg".into(), choices[2])];
        assert_eq!(kept_choices(&scans, merged, &now), Decisions::from(expected));
        let other = (merged.1, merged.0);
        assert!(kept_choices(&scans, other, &now).is_empty(), "another import has its own");
    }

    #[test]
    fn a_file_in_doubt_is_compared_with_what_it_may_be() {
        let judged = |verdict| Judgement { takeout: "a.jpg".into(), verdict };
        let candidates = vec![PathBuf::from("mine.jpg")];
        let doubted = Verdict::Review { doubt: Doubt::Burst, candidates: candidates.clone() };
        assert_eq!(compared_with(&judged(doubted)), candidates);
        assert_eq!(compared_with(&judged(Verdict::Import)), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_file_left_out_for_another_is_asked_about_once_that_is_gone() {
        let folder = tempfile::tempdir().expect("temp");
        let (merged, files) = import();
        let (mine, other) = (facts("mine.jpg", 8), facts("other.jpg", 9));
        let chosen = [
            choosing(&files[0], Choice::KeepOriginal, &[&mine, &other]),
            choosing(&files[1], Choice::ImportTakeout, &[&mine]),
            choosing(&files[2], Choice::KeepOriginal, &[&files[1]]),
        ];
        keep_choices(folder.path(), merged, &chosen).expect("kept");
        let left = |library: &[Facts], takeout: &[Facts]| {
            let kept = kept_choices(folder.path(), merged, &found(library, takeout));
            kept.into_keys().map(|path| path.display().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(left(&[mine, other.clone()], &files), ["a.jpg", "b.jpg", "c.jpg"]);
        assert_eq!(left(&[other], &files), ["b.jpg", "c.jpg"]);
        assert!(left(&[], &files[2..]).is_empty(), "the better one is gone too");
    }
}
