//! Where each library is backed up, one place a line: library, folder and
//! the day it was last backed up there in full, or `-`, apart by tabs.

use std::path::PathBuf;

use crate::app::library::backup::{Backups, Place};

pub(super) fn read(text: &str) -> Backups {
    let mut backups = Backups::default();
    for (library, place) in text.lines().filter_map(line) {
        backups.add(library, place);
    }
    backups
}

fn line(line: &str) -> Option<(PathBuf, Place)> {
    let mut fields = line.split('\t');
    let (library, folder, last) = (fields.next()?, fields.next()?, fields.next()?);
    let last = (last != "-").then(|| last.to_owned());
    Some((PathBuf::from(library), Place { folder: PathBuf::from(folder), last }))
}

pub(super) fn text(backups: &Backups) -> String {
    let line = |(library, place): (&PathBuf, &Place)| {
        let last = place.last.as_deref().unwrap_or("-");
        format!("{}\t{}\t{last}\n", library.display(), place.folder.display())
    };
    backups.each().map(line).collect()
}
