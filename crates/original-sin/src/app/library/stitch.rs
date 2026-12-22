//! Panoramas stitched from photos taken turning the camera from one spot,
//! saved beside the photo the others were placed against and added to
//! the library.

use std::path::PathBuf;

use sin_core::Facts;
use sin_output::made::Source;
use sin_stitch::panorama::{FEWEST, MOST};

use super::{Cmd, Library};
use crate::app::tasks::Kind;

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// The panorama, saved in the library.
    Stitched(PathBuf, Box<Result<Facts, String>>),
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
            Msg::Stitched(root, stitched) => {
                self.made(Kind::Stitch, (&root, *stitched), "panorama");
                Vec::new()
            }
        }
    }

    fn start_stitch(&mut self) -> Vec<Cmd> {
        let photos = "overlapping photos, taken turning the camera from one spot";
        let Some((root, items)) = self.chosen_for(Kind::Stitch, (FEWEST, MOST), photos) else {
            return Vec::new();
        };
        let total = 2 * items.len();
        self.start(Kind::Stitch, total, Cmd::Stitch(Stitching { root, items }))
    }
}

#[cfg(test)]
mod tests {

    use sin_catalog::Entry;
    use sin_core::{ContentHash, MediaKind};

    use super::*;
    use crate::app::library::testing::{choosing, library};

    #[test]
    fn the_chosen_photos_are_stitched_in_the_order_shown() {
        let all = ["a.jpg", "b.jpg", "c.jpg", "d.mp4"];
        let mut library = choosing(&all, &all);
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
        library.stitch(Msg::Stitched("/lib".into(), Box::new(Ok(facts))));
        let at = library.catalog.find(&path).expect("added");
        assert!(library.catalog.get(at).is_some_and(|entry: &Entry| !entry.is_video()));
        assert_eq!(library.focus, Some(at));
        let told = "Saved the panorama as a (Panorama).jpg.";
        assert_eq!((library.tasks.is_empty(), library.notice.as_deref()), (true, Some(told)));
    }
}
