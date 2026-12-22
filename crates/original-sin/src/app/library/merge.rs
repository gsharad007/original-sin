//! Bracketed exposures merged into one photo, saved beside the photo the
//! others were lined up with and added to the library.

use std::path::{Path, PathBuf};

use sin_catalog::{Entry, Meta};
use sin_core::Facts;
use sin_output::made::{Origin, Source};
use sin_stitch::merge::{FEWEST, MOST};

use super::{Cmd, Library};
use crate::app::tasks::Kind;

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// The merged photo, saved in the library.
    Merged(PathBuf, Box<Result<Facts, String>>),
}

/// The photos to merge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merging {
    pub root: PathBuf,
    pub items: Vec<Source>,
}

impl Library {
    pub(super) fn merge(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Start => self.start_merge(),
            Msg::Merged(root, merged) => {
                self.made(Kind::Merge, (&root, *merged), "merged photo");
                Vec::new()
            }
        }
    }

    fn start_merge(&mut self) -> Vec<Cmd> {
        let photos = "photos of one scene, each taken at a different exposure";
        let Some((root, items)) = self.chosen_for(Kind::Merge, (FEWEST, MOST), photos) else {
            return Vec::new();
        };
        let total = 2 * items.len();
        self.start(Kind::Merge, total, Cmd::Merge(Merging { root, items }))
    }

    /// The library's folder and the chosen photos, when `kind` of work may
    /// start and `fewest` to `most` photos are chosen; otherwise says why
    /// not, asking for that many `photos`.
    pub(super) fn chosen_for(
        &mut self,
        kind: Kind,
        (fewest, most): (usize, usize),
        photos: &str,
    ) -> Option<(PathBuf, Vec<Source>)> {
        let root = self.root.clone()?;
        if let Some(why) = self.tasks.why_not(kind) {
            self.notice = Some(why);
            return None;
        }
        let items = self.chosen_photos();
        if !(fewest..=most).contains(&items.len()) {
            self.notice = Some(format!("Choose {fewest} to {most} {photos}."));
            return None;
        }
        Some((root, items))
    }

    /// The chosen photos, in the order shown; never videos.
    pub fn chosen_photos(&self) -> Vec<Source> {
        self.photos_shown(|at| self.selected.contains(at))
    }

    /// The photos shown that `keep` takes, in the order shown; never
    /// videos.
    pub(super) fn photos_shown(&self, keep: impl Fn(&usize) -> bool) -> Vec<Source> {
        let chosen = self.shown.iter().filter(|at| keep(at));
        let photos = chosen.filter_map(|&at| self.catalog.get(at)).filter(|e| !e.is_video());
        photos.map(source).collect()
    }

    /// Adds a photo made from others to the library it was made in and puts
    /// the focus on it, or says why it was not made. When another library
    /// is open now, only says where it is.
    pub(super) fn made(
        &mut self,
        kind: Kind,
        (root, made): (&Path, Result<Facts, String>),
        what: &str,
    ) {
        self.tasks.finish(kind);
        let here = self.root.as_deref() == Some(root);
        self.notice = Some(match &made {
            Ok(facts) if here => format!("Saved the {what} as {}.", facts.path.display()),
            Ok(facts) => format!("Saved the {what} as {}.", root.join(&facts.path).display()),
            Err(why) => why.clone(),
        });
        if let Some(facts) = made.ok().filter(|_| here) {
            self.add_made(facts);
        }
    }

    /// Adds a photo now in the library's folder, with the focus on it.
    fn add_made(&mut self, facts: Facts) {
        let meta = facts.said.as_deref().map(Meta::told).unwrap_or_default();
        if let Some(at) = self.catalog.add(Entry::new(facts, meta)) {
            self.recount();
            self.reselect();
            self.selected.clear();
            self.focus = self.shown.contains(&at).then_some(at);
        }
    }
}

/// The photo as shown, and what a photo made from it keeps of it: when
/// and where it was taken, by what camera, and what a copy of it carries.
pub(super) fn source(entry: &Entry) -> Source {
    let origin = Origin {
        relative: entry.path().to_path_buf(),
        taken: entry.local(),
        place: entry.place(),
        camera: entry.facts.camera.clone(),
        xmp: sin_catalog::xmp::for_copy(entry, true),
    };
    Source { rotation: entry.meta.rotation, origin }
}

#[cfg(test)]
mod tests {

    use sin_core::{ContentHash, MediaKind, Said};

    use super::*;
    use crate::app::library::testing::{choosing, library};

    #[test]
    fn the_chosen_photos_are_merged_in_the_order_shown() {
        let mut library =
            choosing(&["a.jpg", "b.jpg", "c.jpg", "d.mp4"], &["c.jpg", "a.jpg", "d.mp4"]);
        let names: Vec<PathBuf> =
            library.chosen_photos().into_iter().map(|item| item.origin.relative).collect();
        assert_eq!(names, [PathBuf::from("c.jpg"), PathBuf::from("a.jpg")]);
        let commands = library.merge(Msg::Start);
        assert!(matches!(&commands[..], [Cmd::Merge(merging)] if merging.items.len() == 2));
        let task = library.tasks.get(Kind::Merge).map(|task| (task.name, task.total));
        assert_eq!(task, Some(("Merging exposures", 4)));
    }

    #[test]
    fn one_photo_or_too_many_is_refused() {
        let names: Vec<String> = (0..=MOST).map(|n| format!("{n}.jpg")).collect();
        let mut library = library(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let told = "Choose 2 to 9 photos of one scene, each taken at a different exposure.";
        library.selected = [0].into();
        assert_eq!(library.merge(Msg::Start), Vec::<Cmd>::new());
        assert_eq!(library.notice.as_deref(), Some(told));
        library.selected = (0..=MOST).collect();
        assert_eq!(library.merge(Msg::Start), Vec::<Cmd>::new());
        library.tasks.start(Kind::Organise, 0);
        library.selected = [0, 1].into();
        assert_eq!(library.merge(Msg::Start), Vec::<Cmd>::new());
        assert_eq!(library.notice.as_deref(), Some("Moving files has to finish first."));
    }

    #[test]
    fn a_photo_merged_in_another_library_is_not_added_to_this_one() {
        let mut library = library(&["a.jpg"]);
        library.tasks.start(Kind::Merge, 4);
        let content = ContentHash::from_bytes([7; 32]);
        let facts = Facts::bare("trip/b (HDR).tif".into(), MediaKind::Photo, content);
        library.merge(Msg::Merged("/other".into(), Box::new(Ok(facts))));
        assert_eq!((library.catalog.len(), library.tasks.is_empty()), (1, true));
        let file = Path::new("/other").join("trip/b (HDR).tif");
        let told = format!("Saved the merged photo as {}.", file.display());
        assert_eq!(library.notice, Some(told));
    }

    #[test]
    fn a_merged_photo_joins_the_library_with_what_it_says_and_the_focus() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.tasks.start(Kind::Merge, 4);
        library.selected = [0, 1].into();
        let path = PathBuf::from("a (HDR).tif");
        let said = Said { caption: Some("Dawn".into()), ..Said::default() };
        let facts = Facts {
            said: Some(Box::new(said)),
            ..Facts::bare(path.clone(), MediaKind::Photo, ContentHash::from_bytes([7; 32]))
        };
        library.merge(Msg::Merged("/lib".into(), Box::new(Ok(facts))));
        let at = library.catalog.find(&path).expect("added");
        assert_eq!((library.focus, library.selected.len()), (Some(at), 0));
        let caption = library.catalog.get(at).and_then(Entry::caption).map(str::to_owned);
        assert_eq!(caption.as_deref(), Some("Dawn"));
        let told = "Saved the merged photo as a (HDR).tif.";
        assert_eq!((library.tasks.is_empty(), library.notice.as_deref()), (true, Some(told)));
        library.merge(Msg::Merged("/lib".into(), Box::new(Err("Disk full".into()))));
        assert_eq!(library.notice.as_deref(), Some("Disk full"));
    }
}
