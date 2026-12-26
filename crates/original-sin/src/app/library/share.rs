//! Sharing photos as a web gallery: a folder of its own holding a page that
//! shows them, made in the background and opened once ready. Its title
//! also names the Drive folders uploads go in.

use std::path::PathBuf;

use sin_catalog::picks::Mark;
use sin_catalog::{Collection, Entry};
use sin_output::gallery::{Gallery, GalleryItem, GalleryOptions};

use super::{Cmd, Library};
use crate::app::library::Field;
use crate::app::tasks::Kind;
use crate::text;

/// The longest side of a gallery's large photos when the export settings
/// keep the size: sharp on a large screen, quick to load.
const SIDE: u32 = 2048;

#[derive(Debug)]
pub enum Msg {
    /// The gallery is made, or why not.
    Made(Result<Gallery, String>),
}

/// A gallery to make: which photos, from which library, and how.
#[derive(Debug, PartialEq, Eq)]
pub struct Making {
    pub root: PathBuf,
    pub items: Vec<GalleryItem>,
    pub options: GalleryOptions,
}

impl Library {
    pub(super) fn share(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Made(made) => self.made_gallery(made),
        }
    }

    /// Makes a gallery of the photos in `batch` in a new folder inside
    /// `parent`, sized and stamped as the export settings say.
    pub(super) fn make_gallery(
        &mut self,
        root: PathBuf,
        parent: PathBuf,
        batch: &[usize],
    ) -> Vec<Cmd> {
        let items = self.gallery_items(batch);
        if items.is_empty() {
            self.notice = Some("There are no photos here for a gallery.".to_owned());
            return Vec::new();
        }
        let options = GalleryOptions {
            parent,
            title: self.share_title(),
            side: self
                .draft(Field::Side)
                .trim()
                .parse()
                .ok()
                .filter(|&side| side > 0)
                .unwrap_or(SIDE),
            watermark: self.watermark(),
        };
        self.start(Kind::Gallery, items.len(), Cmd::Gallery(Making { root, items, options }))
    }

    fn gallery_items(&self, batch: &[usize]) -> Vec<GalleryItem> {
        let entries = batch.iter().filter_map(|&at| self.catalog.get(at));
        let photos = entries.zip(self.catalog.marks(batch)).filter(|(e, _)| !e.is_video());
        photos.map(|(e, mark)| item(e, mark, self.copy_xmp(e))).collect()
    }

    /// The title typed for galleries and uploads, else the name of what is
    /// shown.
    pub fn share_title(&self) -> String {
        let typed = self.draft(Field::ShareTitle).trim();
        if typed.is_empty() { title_of(&self.collection) } else { typed.to_owned() }
    }

    fn made_gallery(&mut self, made: Result<Gallery, String>) -> Vec<Cmd> {
        self.tasks.finish(Kind::Gallery);
        match made {
            Ok(gallery) => {
                self.notice = Some(notice(&gallery));
                let open = !gallery.stopped && gallery.shown > 0;
                open.then_some(Cmd::OpenPath(gallery.page)).into_iter().collect()
            }
            Err(why) => {
                self.notice = Some(format!("Could not make the gallery: {why}"));
                Vec::new()
            }
        }
    }
}

/// A photo as the gallery shows it, with its caption and the day it was
/// taken, and the details its large copy carries.
fn item(entry: &Entry, mark: Mark, xmp: Option<String>) -> GalleryItem {
    let roughly = entry.roughly().map(|when| when.to_string());
    let when = roughly.or_else(|| entry.days().map(sin_catalog::when::days_text));
    GalleryItem {
        relative: entry.path().to_path_buf(),
        mark,
        rotation: entry.meta.rotation,
        develop: entry.meta.develop.clone(),
        caption: entry.caption().unwrap_or_default().to_owned(),
        when: when.unwrap_or_default(),
        xmp,
    }
}

/// What a gallery of these photos is called unless the user names it.
fn title_of(collection: &Collection) -> String {
    match collection {
        Collection::Album(name)
        | Collection::Person(name)
        | Collection::Country(name)
        | Collection::Town(_, name)
        | Collection::Search(name) => name.clone(),
        Collection::Year(year) => year.to_string(),
        Collection::Favorites => "Favourites".to_owned(),
        Collection::Folder(folder) => folder
            .file_name()
            .map_or_else(|| "Photos".to_owned(), |name| name.to_string_lossy().into_owned()),
        _ => "Photos".to_owned(),
    }
}

fn notice(gallery: &Gallery) -> String {
    let folder = gallery.page.parent().unwrap_or(&gallery.page).display();
    if gallery.stopped {
        return format!(
            "Stopped. The gallery in {folder} shows the {} made.",
            text::photos(gallery.shown)
        );
    }
    let made = format!("Made a web gallery of {}", text::photos(gallery.shown));
    match gallery.problems.as_slice() {
        [] => format!("{made} in {folder}."),
        [only] => format!("{made} in {folder}. One was left out: {only}"),
        [first, ..] => format!(
            "{made} in {folder}. {} were left out, the first: {first}",
            gallery.problems.len()
        ),
    }
}

#[cfg(test)]
mod tests;
