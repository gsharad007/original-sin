use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use sin_core::ContentHash;

const FOLDER: &str = ".original-sin";
const FILE: &str = "imported.tsv";

#[derive(Debug, Default)]
pub(crate) struct Ledger {
    sources: HashMap<ContentHash, Vec<ContentHash>>,
}

fn file_of(library: &Path) -> PathBuf {
    library.join(FOLDER).join(FILE)
}

impl Ledger {
    pub(crate) fn load(library: &Path) -> Self {
        let text = fs::read_to_string(file_of(library)).unwrap_or_default();
        let sources = text.lines().filter_map(|line| line.split_once('\t')).fold(
            HashMap::<ContentHash, Vec<ContentHash>>::new(),
            |mut acc, (result, source)| {
                if let Some((result, source)) =
                    ContentHash::parse_hex(result).zip(ContentHash::parse_hex(source))
                {
                    acc.entry(result).or_default().push(source);
                }
                acc
            },
        );
        Self { sources }
    }

    pub(crate) fn sources_of(&self, result: &ContentHash) -> Vec<ContentHash> {
        self.sources.get(result).cloned().unwrap_or_default()
    }
}

pub(crate) fn record(
    library: &Path,
    result: &ContentHash,
    source: &ContentHash,
) -> std::io::Result<()> {
    let file = file_of(library);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut out = OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(out, "{result}\t{source}")
}
