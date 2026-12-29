//! Keeps what the user chose for the files of an import, so that going
//! through a large one can be done in several sittings.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{Choice, ContentHash, Decisions, Edited, Judgement, Verdict};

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
    /// The hashes of the files it may be, which it was compared with, and of
    /// the original for whose sake an edited version was left out.
    pub beside: Vec<ContentHash>,
}

/// The choices kept for an import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// What was chosen for each file.
    pub decisions: Decisions,
    /// The edited versions left out only because their original comes.
    pub for_original: BTreeSet<PathBuf>,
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

    /// Whether the file is still there, with what it held then.
    fn is_of(&self, takeout: &HashMap<&Path, ContentHash>) -> bool {
        let content = takeout.get(Path::new(&self.path));
        content == Some(&ContentHash::from_bytes(self.content))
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

/// The choices kept for this library and Takeout, of files still the same.
///
/// One left out for another file is asked about again once the library no
/// longer holds that other, unless it is still compared with it and the
/// import brings it.
#[must_use]
pub fn kept_choices(folder: &Path, merged: (&Path, &Path), scan: &Scan) -> Kept {
    let bytes = std::fs::read(file_for(folder, merged)).unwrap_or_default();
    let records: Vec<Record> = postcard::from_bytes(&bytes).unwrap_or_default();
    let there = There::of(scan, &records);
    let kept: Vec<&Record> = records.iter().filter(|record| there.stands(record)).collect();
    let left = kept.iter().filter(|record| !record.is_copied && there.has_original(record));
    let for_original = left.map(|record| PathBuf::from(&record.path)).collect();
    Kept { decisions: kept.into_iter().map(chosen).collect(), for_original }
}

/// What the files of a scan hold.
struct There<'a> {
    library: HashSet<ContentHash>,
    takeout: HashMap<&'a Path, ContentHash>,
    /// What the import holds other than in files left out.
    coming: HashSet<ContentHash>,
    /// What each file in doubt is compared with now.
    compared: HashMap<&'a Path, &'a [PathBuf]>,
    /// What the originals of each edited version hold.
    originals: HashMap<&'a Path, Vec<ContentHash>>,
}

impl<'a> There<'a> {
    fn of(scan: &'a Scan, records: &[Record]) -> Self {
        let takeout = scan.takeout.iter().map(|facts| (facts.path(), facts.content)).collect();
        let compared = scan.judgements.iter();
        let compared = compared.map(|judged| (judged.takeout.as_path(), compared_with(judged)));
        let library = scan.library.iter().map(|facts| facts.content).collect();
        let coming = coming(&takeout, records);
        Self { library, coming, compared: compared.collect(), originals: originals(scan), takeout }
    }

    /// Whether what was chosen then would be chosen now.
    fn stands(&self, record: &Record) -> bool {
        let mut beside = record.beside.iter().map(|content| ContentHash::from_bytes(*content));
        let is_there = |content| self.library.contains(&content) || self.brings(record, content);
        record.is_of(&self.takeout) && (record.is_copied || beside.all(is_there))
    }

    /// Whether the import brings what the file was left out for, and it is
    /// still compared with that.
    fn brings(&self, record: &Record, content: ContentHash) -> bool {
        let others = self.compared.get(Path::new(&record.path)).copied().unwrap_or_default();
        let mut others = others.iter().filter_map(|other| self.takeout.get(other.as_path()));
        self.coming.contains(&content)
            && (others.any(|other| *other == content) || self.is_original(record, content))
    }

    fn is_original(&self, record: &Record, content: ContentHash) -> bool {
        let originals = self.originals.get(Path::new(&record.path));
        originals.is_some_and(|originals| originals.contains(&content))
    }

    /// Whether the file was left out for its original.
    fn has_original(&self, record: &Record) -> bool {
        let mut beside = record.beside.iter().map(|content| ContentHash::from_bytes(*content));
        beside.any(|content| self.is_original(record, content))
    }
}

/// What the originals of each edited version hold.
fn originals(scan: &Scan) -> HashMap<&Path, Vec<ContentHash>> {
    let held = |at: &usize| scan.takeout.get(*at).map(|facts| facts.content);
    let edited = Edited::of(&scan.takeout);
    let all = edited.iter().filter_map(|(at, originals)| {
        Some((scan.takeout.get(at)?.path(), originals.iter().filter_map(held).collect()))
    });
    all.collect()
}

/// What the files hold that these choices do not leave out.
fn coming(takeout: &HashMap<&Path, ContentHash>, records: &[Record]) -> HashSet<ContentHash> {
    let is_out = |record: &&Record| !record.is_copied && record.is_of(takeout);
    let out = records.iter().filter(is_out).map(|record| Path::new(&record.path));
    let out: HashSet<&Path> = out.collect();
    let coming = takeout.iter().filter(|(path, _)| !out.contains(*path));
    coming.map(|(_, content)| *content).collect()
}

/// The files a judged one may be, which the user compares it with.
#[must_use]
pub fn compared_with(judgement: &Judgement) -> &[PathBuf] {
    match &judgement.verdict {
        Verdict::Review { candidates, .. } => candidates,
        _ => &[],
    }
}

fn chosen(record: &Record) -> (PathBuf, Choice) {
    let choice = if record.is_copied { Choice::ImportTakeout } else { Choice::KeepOriginal };
    (record.path.clone().into(), choice)
}

#[cfg(test)]
mod tests;
