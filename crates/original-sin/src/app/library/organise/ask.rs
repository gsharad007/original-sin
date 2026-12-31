use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Entry, naming};
use sin_library::organise::Job;

use super::{Ask, Asked, Renaming, SIDECARS, TRASH, hidden, place};
use crate::app::library::Library;

impl Library {
    /// Asks to move the chosen photos into `folder`, which must be in the
    /// library.
    pub(crate) fn ask_move(&mut self, folder: &Path) {
        let Some(root) = self.root.clone().filter(|_| self.ready()) else { return };
        let Some(inside) = self.library_place(&root, folder) else {
            self.notice = Some("Choose a folder inside the library or one added to it.".to_owned());
            return;
        };
        let photos = self.at_hand(self.files_of(&self.in_order()));
        if photos.is_empty() {
            return;
        }
        let moves = self.moves_into(&photos, &inside);
        if moves.is_empty() {
            self.notice = Some("They are in that folder already.".to_owned());
            return;
        }
        let question = format!("Move {} to {}?", self.counted(&photos), place(&inside));
        let job = Job::Relocate(moves);
        self.organising.ask =
            Some(Ask { job: Asked::Files(job), question, detail: SIDECARS, action: "Move" });
    }

    /// A folder as the library knows it: its path inside the library's own
    /// folder, or its full path in a folder added to the library.
    fn library_place(&self, root: &Path, folder: &Path) -> Option<PathBuf> {
        if let Ok(inside) = folder.strip_prefix(root) {
            return (!hidden(inside)).then(|| inside.to_path_buf());
        }
        let added = self.folders.iter().any(|(added, _)| folder.starts_with(added));
        added.then(|| folder.to_path_buf())
    }

    /// Where each photo would go in `folder`, leaving out those already there.
    fn moves_into(&self, photos: &[usize], folder: &Path) -> Vec<(PathBuf, PathBuf)> {
        let paths = self.paths(photos).into_iter();
        let moves = paths.filter_map(|from| Some((folder.join(from.file_name()?), from)));
        moves.filter(|(to, from)| to != from).map(|(to, from)| (from, to)).collect()
    }

    pub(super) fn ask_trash(&mut self) {
        if !self.ready() {
            return;
        }
        let chosen = self.at_hand(self.in_order());
        let (copies, photos): (Vec<usize>, Vec<usize>) =
            chosen.into_iter().partition(|&at| self.catalog.get(at).is_some_and(Entry::is_copy));
        if photos.is_empty() {
            return self.ask_forget(&copies);
        }
        let question =
            format!("Move {} to the trash?{}", self.counted(&photos), self.lost_with(&photos));
        let job = Job::Trash(self.paths(&photos));
        self.organising.ask =
            Some(Ask { job: Asked::Files(job), question, detail: TRASH, action: "Move to trash" });
    }

    pub(super) fn open_rename(&mut self) {
        if !self.ready() {
            return;
        }
        let photos = self.at_hand(self.files_of(&self.in_order()));
        if photos.is_empty() {
            return;
        }
        let template = match photos[..] {
            [one] => self.catalog.get(one).and_then(|e| e.path().file_stem()),
            _ => None,
        };
        let template =
            template.map_or_else(|| "{date}-{seq}".to_owned(), |s| s.to_string_lossy().into());
        self.rename_as(photos, template);
    }

    /// Asks for these photos to be named by the pattern.
    pub(in crate::app::library) fn rename_as(&mut self, photos: Vec<usize>, template: String) {
        let names = self.new_names(&photos, &template);
        let problem = self.rename_problem(&names);
        self.organising.renaming = Some(Renaming { photos, template, names, problem });
    }

    /// Each photo's path and the one the pattern gives it, keeping its
    /// extension. Files stacked with a photo take its new name, each with
    /// its own extension, so they stay together.
    fn new_names(&self, photos: &[usize], template: &str) -> Vec<(PathBuf, PathBuf)> {
        let named = photos.par_iter().enumerate().map(|(place, &at)| {
            let Some(entry) = self.catalog.get(at) else { return Vec::new() };
            let extension = entry.path().extension().unwrap_or_default().to_string_lossy();
            let name = naming::file_name(template, entry, place + 1, &extension);
            let renamed = entry.path().with_file_name(name);
            let partners = self.with_partners(vec![at], false).into_iter().filter(|&p| p != at);
            let partners = partners.filter_map(|p| self.catalog.get(p)).map(|partner| {
                let extension = partner.path().extension().unwrap_or_default();
                (partner.path().to_path_buf(), renamed.with_extension(extension))
            });
            let mut names: Vec<_> = partners.collect();
            names.push((entry.path().to_path_buf(), renamed));
            names
        });
        named.flatten_iter().collect()
    }

    /// Why these names cannot be given, if they cannot.
    fn rename_problem(&self, names: &[(PathBuf, PathBuf)]) -> Option<String> {
        let mut seen = HashSet::with_capacity(names.len());
        if let Some((_, twice)) = names.iter().find(|(_, to)| !seen.insert(to)) {
            let name = twice.file_name().unwrap_or_default().to_string_lossy();
            return Some(format!("Two photos would both be {name}. Add {{seq}} to number them."));
        }
        let is_taken =
            |(from, to): &&(PathBuf, PathBuf)| from != to && self.catalog.find(to).is_some();
        if let Some((_, to)) = names.par_iter().find_first(is_taken) {
            return Some(format!("{} is already in the library.", to.display()));
        }
        names.iter().all(|(from, to)| from == to).then(|| "Nothing would change.".to_owned())
    }
}
