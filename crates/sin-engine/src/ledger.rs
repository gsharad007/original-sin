use std::collections::HashMap;
use std::fs;
use std::path::Path;

use sin_core::ContentHash;

const FOLDER: &str = ".original-sin";
const FILE: &str = "imported.tsv";

/// Which Takeout files the library's files were copied from, where an
/// earlier version wrote their time and place into the copies.
#[derive(Debug, Default)]
pub(crate) struct Ledger {
    sources: HashMap<ContentHash, Vec<ContentHash>>,
}

impl Ledger {
    pub(crate) fn load(library: &Path) -> Self {
        let text = fs::read_to_string(library.join(FOLDER).join(FILE)).unwrap_or_default();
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
