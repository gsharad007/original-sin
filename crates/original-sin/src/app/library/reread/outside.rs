//! What other programs wrote in the library while it is open: taken in at
//! once, without reading the library again.

use std::fmt::Write as _;
use std::path::PathBuf;

use sin_catalog::{Held, Meta};
use sin_engine::Reuse;
use sin_library::{Opened, Retold};

use crate::app::library::load::Found;
use crate::app::library::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text;

/// The most files named at once.
const NAMED: usize = 3;

impl Library {
    /// Has what these files say read, once what is being saved is on disk:
    /// most of them are the app's own.
    pub(in crate::app::library) fn retell(root: PathBuf, files: Vec<PathBuf>) -> Vec<Cmd> {
        if files.is_empty() { Vec::new() } else { vec![Cmd::Retell { root, files }] }
    }

    /// Takes in what those files said, unless something was changed since
    /// they were read: then they are read again.
    pub(in crate::app::library) fn retold(
        &mut self,
        root: PathBuf,
        (files, told): (Vec<PathBuf>, Retold),
    ) -> Vec<Cmd> {
        if self.tasks.is_running(Kind::Save) {
            return Self::retell(root, files);
        }
        if self.tasks.is_running(Kind::Open) || self.tasks.is_running(Kind::Organise) {
            // WHY: the reading may have passed these already, and photos on their way have none
            self.noticed = true;
            return Vec::new();
        }
        let is_known =
            |(path, copy, _): &(PathBuf, u16, Meta)| self.catalog.find_copy(path, *copy).is_some();
        if !told.photos.iter().all(is_known) {
            return self.pick_up(root);
        }
        self.take_retold(told)
    }

    fn take_retold(&mut self, told: Retold) -> Vec<Cmd> {
        let photos = told.photos.into_iter();
        let before: Vec<(usize, Held<Meta>)> =
            photos.filter_map(|(path, copy, meta)| self.say_anew((path, copy), meta)).collect();
        let albums = told.albums.filter(|albums| *albums != self.catalog.albums);
        self.shares = told.shares.unwrap_or_else(|| std::mem::take(&mut self.shares));
        if before.is_empty() && albums.is_none() {
            return Vec::new();
        }
        let is_changed = |at: usize| before.iter().any(|(changed, _)| *changed == at);
        self.history.follow(|at| (!is_changed(at)).then_some(at), albums.is_none());
        self.catalog.albums = albums.unwrap_or_else(|| self.catalog.albums.clone());
        self.show_retold(&before)
    }

    /// Says this of a photo instead; gives what was said, if that was not
    /// the same.
    fn say_anew(
        &mut self,
        (path, copy): (PathBuf, u16),
        meta: Meta,
    ) -> Option<(usize, Held<Meta>)> {
        let at = self.catalog.find_copy(&path, copy)?;
        let is_new = self.catalog.get(at)?.meta != meta;
        is_new.then(|| self.catalog.replace_meta(at, meta)).flatten().map(|before| (at, before))
    }

    fn show_retold(&mut self, before: &[(usize, Held<Meta>)]) -> Vec<Cmd> {
        self.name_places_of(before.iter().map(|(at, _)| *at).collect());
        self.catalog.recount(&mut self.overview, before);
        self.reselect();
        self.sync_drafts();
        if !before.is_empty() {
            self.notice = Some(told_of(before.len()));
        }
        self.regroup()
    }
}

fn told_of(photos: usize) -> String {
    format!("Another program changed what is said of {}.", text::photos(photos))
}

/// What to say of a reading: what a reading of every file found, if that
/// was asked for, and that nothing could be kept for next time.
pub(in crate::app::library) fn told(found: &Found) -> Option<String> {
    let Opened { reuse, unkept, .. } = &found.opened;
    let mut said = if found.again { rehashed(reuse) } else { String::new() };
    if let Some(why) = unkept {
        let next = "What was read could not be kept, so it has to be read again next time";
        _ = write!(said, " {next}: {why}.");
    }
    Some(said.trim_start().to_owned()).filter(|said| !said.is_empty())
}

fn rehashed(reuse: &Reuse) -> String {
    let read = text::count(reuse.read);
    let altered = &reuse.altered;
    if altered.is_empty() {
        return format!("Read {read} files again. All hold what they held before.");
    }
    let (named, count) = (first_of(altered), text::count(altered.len()));
    format!("Read {read} files again. {count} hold something else than before: {named}.")
}

fn first_of(files: &[PathBuf]) -> String {
    let named = files.iter().take(NAMED).map(|path| path.display().to_string());
    let more = (files.len() > NAMED).then(|| "and more".to_owned());
    named.chain(more).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests;
