//! Panoramas stitched from photos taken turning the camera from one spot,
//! saved beside the photo the others were placed against and added to
//! the library.

use std::path::PathBuf;

use sin_core::Facts;
use sin_library::made::Source;
use sin_library::panorama::{FEWEST, MOST};

use super::{Cmd, Library};
use crate::app::tasks::Kind;

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// The panorama, saved in the library.
    Stitched(Box<Result<Facts, String>>),
}

/// The photos to stitch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stitching {
    pub root: PathBuf,
    pub items: Vec<Source>,
}

impl Library {
    pub(super) fn stitch(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Start => self.start_stitch(),
            Msg::Stitched(stitched) => {
                self.made(Kind::Stitch, *stitched, "panorama");
                Vec::new()
            }
        }
    }

    fn start_stitch(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        if let Some(why) = self.tasks.why_not(Kind::Stitch) {
            self.notice = Some(why);
            return Vec::new();
        }
        let items = self.chosen_photos();
        if !(FEWEST..=MOST).contains(&items.len()) {
            self.notice = Some(format!(
                "Choose {FEWEST} to {MOST} overlapping photos, taken turning the camera from one spot."
            ));
            return Vec::new();
        }
        let total = 2 * items.len();
        self.start(Kind::Stitch, total, Cmd::Stitch(Stitching { root, items }))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sin_catalog::Entry;
    use sin_core::{ContentHash, MediaKind};

    use super::*;
    use crate::app::library::testing::library;

    #[test]
    fn the_chosen_photos_are_stitched_in_the_order_shown() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg", "d.mp4"]);
        let at = |name: &str| library.catalog.find(Path::new(name)).expect("found");
        library.selected = [at("a.jpg"), at("b.jpg"), at("c.jpg"), at("d.mp4")].into();
        let commands = library.stitch(Msg::Start);
        assert!(matches!(&commands[..], [Cmd::Stitch(stitching)] if stitching.items.len() == 3));
        let task = library.tasks.get(Kind::Stitch).map(|task| (task.name, task.total));
        assert_eq!(task, Some(("Stitching a panorama", 6)));
        assert_eq!(library.stitch(Msg::Start), Vec::<Cmd>::new(), "one at a time");
    }

    #[test]
    fn one_photo_is_refused() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.selected = [0].into();
        assert_eq!(library.stitch(Msg::Start), Vec::<Cmd>::new());
        let told = "Choose 2 to 16 overlapping photos, taken turning the camera from one spot.";
        assert_eq!(library.notice.as_deref(), Some(told));
    }

    #[test]
    fn a_panorama_joins_the_library_with_the_focus() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.tasks.start(Kind::Stitch, 4);
        let path = PathBuf::from("a (Panorama).jpg");
        let facts = Facts::bare(path.clone(), MediaKind::Photo, ContentHash::from_bytes([9; 32]));
        library.stitch(Msg::Stitched(Box::new(Ok(facts))));
        let at = library.catalog.find(&path).expect("added");
        assert!(library.catalog.get(at).is_some_and(|entry: &Entry| !entry.is_video()));
        assert_eq!(library.focus, Some(at));
        let told = "Saved the panorama as a (Panorama).jpg.";
        assert_eq!((library.tasks.is_empty(), library.notice.as_deref()), (true, Some(told)));
    }
}
