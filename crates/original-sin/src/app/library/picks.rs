//! Taking in the picks that people shown a gallery send back: those they
//! picked go in an album, and what they remark is kept as the photos' notes.

use std::path::PathBuf;

use sin_catalog::Edit;
use sin_catalog::picks::{self, Picked};

use super::history::Step;
use super::{Cmd, Library, browse};
use crate::text;

/// What is typed into the dialog so far, and the photos it is of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picking {
    pub text: String,
    pub picked: Picked,
    /// The album those picked go in.
    pub album: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Ask,
    Type(String),
    Confirm,
    Cancel,
}

impl Picking {
    fn read(text: String, library: &Library) -> Self {
        let picks = picks::read(&text);
        let title = picks.title.as_deref().filter(|title| !title.is_empty());
        let album = title.map_or_else(|| "Picks".to_owned(), |title| format!("{title} picks"));
        Self { picked: picks.among(&library.catalog), text, album }
    }

    /// Whether there is anything to take in.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.picked.photos.is_empty() && self.picked.remarks.is_empty()
    }

    /// What the text holds, or why it will not do.
    pub fn summary(&self) -> Result<String, &'static str> {
        if !self.is_empty() || self.text.trim().is_empty() {
            return Ok(self.told());
        }
        Err(if self.picked.lost > 0 {
            "None of these photos are here."
        } else {
            "No picks in this."
        })
    }

    fn told(&self) -> String {
        let Picked { photos, remarks, lost } = &self.picked;
        let album =
            format!("{} for the album \u{201c}{}\u{201d}", text::photos(photos.len()), self.album);
        let remarked = format!("{} remarked on", text::count(remarks.len()));
        let gone = format!("{} not in this library", text::count(*lost));
        let said = [(photos.len(), album), (remarks.len(), remarked), (*lost, gone)];
        let said = said.into_iter().filter(|(count, _)| *count > 0).map(|(_, said)| said);
        said.collect::<Vec<_>>().join(" \u{b7} ")
    }
}

impl Library {
    pub(super) fn pick(&mut self, msg: Msg) -> Vec<Cmd> {
        self.picking = match msg {
            Msg::Ask => Some(Picking::read(String::new(), self)),
            Msg::Type(text) => Some(Picking::read(text, self)),
            Msg::Confirm => return self.take_picks(),
            Msg::Cancel => None,
        };
        Vec::new()
    }

    /// Finds the photos of what is typed again, once there is another
    /// catalog.
    pub(super) fn pick_again(&mut self) {
        let text = self.picking.take().map(|picking| picking.text);
        self.picking = text.map(|text| Picking::read(text, self));
    }

    /// The album and the notes are one step to undo.
    fn take_picks(&mut self) -> Vec<Cmd> {
        let picking = self.picking.take_if(|picking| !picking.is_empty());
        picking.map(|picking| self.adopt_picks(&picking)).unwrap_or_default()
    }

    fn adopt_picks(&mut self, picking: &Picking) -> Vec<Cmd> {
        let albums = Some(self.catalog.albums.clone());
        self.put_together(picking);
        let remarks = picking.picked.remarks.iter();
        let metas = remarks.flat_map(|(at, remark)| self.remark(*at, remark)).collect();
        let commands = self.remember(Step { metas, albums, ..Step::default() });
        self.show_picks(picking);
        commands
    }

    /// Puts those picked in their album.
    fn put_together(&mut self, picking: &Picking) {
        let photos = self.with_partners(picking.picked.photos.clone(), false);
        let photos = photos.iter().filter_map(|&at| self.catalog.get(at));
        let paths: Vec<PathBuf> = photos.map(|entry| entry.path().to_path_buf()).collect();
        if !paths.is_empty() {
            self.catalog.albums.add(&picking.album, paths.iter().map(PathBuf::as_path));
        }
    }

    fn show_picks(&mut self, picking: &Picking) {
        if !picking.picked.photos.is_empty() {
            let album = sin_catalog::Collection::Album(picking.album.clone());
            self.browse(browse::Msg::Show(album));
        }
        self.notice = picking.summary().ok().map(|said| format!("Taken in: {said}."));
    }

    /// Adds a remark to a photo's note, unless it says so already.
    fn remark(
        &mut self,
        at: usize,
        remark: &str,
    ) -> Vec<(usize, sin_catalog::Held<sin_catalog::Meta>)> {
        let note = self.catalog.get(at).and_then(|entry| entry.meta.note.clone());
        let known = note.as_ref().is_some_and(|note| note.contains(remark));
        let note = note.map_or_else(|| remark.to_owned(), |note| format!("{note} \u{b7} {remark}"));
        if known { Vec::new() } else { self.catalog.apply(&[at], &Edit::Note(Some(note))) }
    }
}

#[cfg(test)]
mod tests;
