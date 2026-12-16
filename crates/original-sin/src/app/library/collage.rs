//! Collages: a dialog for style, shape and background, then a new photo made
//! from the chosen ones and added to the library.

use std::path::PathBuf;

use sin_catalog::{Entry, Meta};
use sin_core::Facts;
use sin_library::collage::{CollageOptions, Shape, Style};
use sin_library::sheet::SheetItem;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// A collage holds no more photos than this; past it, the first are used.
pub(crate) const MOST: usize = 100;

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Close,
    Style(Style),
    Shape(Shape),
    White(bool),
    Spaced(bool),
    Make,
    /// The new photo, saved in the library.
    Made(Box<Result<Facts, String>>),
}

/// The collage to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Making {
    pub root: PathBuf,
    pub items: Vec<SheetItem>,
    pub options: CollageOptions,
}

/// The collage dialog, and the settings it keeps between collages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Collaging {
    pub open: bool,
    pub options: CollageOptions,
}

impl Library {
    pub(super) fn collage(&mut self, msg: Msg) -> Vec<Cmd> {
        let options = &mut self.collaging.options;
        match msg {
            Msg::Style(style) => options.style = style,
            Msg::Shape(shape) => options.shape = shape,
            Msg::White(white) => options.white = white,
            Msg::Spaced(spaced) => options.spaced = spaced,
            Msg::Open => self.open_collage(),
            Msg::Close => self.collaging.open = false,
            Msg::Make => return self.make_collage(),
            Msg::Made(made) => self.made_collage(*made),
        }
        Vec::new()
    }

    fn open_collage(&mut self) {
        if self.root.is_none() {
            return;
        }
        if let Some(why) = self.tasks.why_not(Kind::Collage) {
            self.notice = Some(why);
        } else if self.collage_photos().len() < 2 {
            self.notice = Some("Choose two or more photos for a collage.".to_owned());
        } else {
            self.collaging.open = true;
        }
    }

    /// Where the photos for a collage are: the chosen ones in the order
    /// shown, or every one shown when fewer than two are chosen; never
    /// videos, and no more than [`MOST`].
    pub fn collage_photos(&self) -> Vec<usize> {
        self.shown_or_chosen(MOST)
    }

    /// The chosen photos in the order shown, or every one shown when fewer
    /// than two are chosen; never videos, and no more than `most`.
    pub(super) fn shown_or_chosen(&self, most: usize) -> Vec<usize> {
        let everything = self.selected.len() < 2;
        let chosen =
            self.shown.iter().copied().filter(|at| everything || self.selected.contains(at));
        let photos = chosen.filter(|&at| self.catalog.get(at).is_some_and(|e| !e.is_video()));
        photos.take(most).collect()
    }

    pub fn to_collage(&self) -> Vec<SheetItem> {
        self.sheet_items(&self.collage_photos())
    }

    fn make_collage(&mut self) -> Vec<Cmd> {
        self.collaging.open = false;
        let Some(root) = self.root.clone() else { return Vec::new() };
        let items = self.to_collage();
        if items.len() < 2 {
            return Vec::new();
        }
        let (total, options) = (items.len(), self.collaging.options);
        self.start(Kind::Collage, total, Cmd::Collage(Making { root, items, options }))
    }

    /// Adds the new collage to the library and puts the focus on it.
    fn made_collage(&mut self, made: Result<Facts, String>) {
        self.tasks.finish(Kind::Collage);
        let facts = match made {
            Ok(facts) => facts,
            Err(why) => {
                self.notice = Some(why);
                return;
            }
        };
        let name = facts.path.display().to_string();
        if let Some(at) = self.catalog.add(Entry::new(facts, Meta::default())) {
            self.recount();
            self.reselect();
            self.selected.clear();
            self.focus = self.shown.contains(&at).then_some(at);
        }
        self.notice = Some(format!("Saved the collage as {name}."));
    }
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, MediaKind};
    use sin_library::collage::Shape;

    use super::*;
    use crate::app::library::testing::library;

    fn made(library: &Library) -> Option<(usize, CollageOptions)> {
        match library.to_collage().len() {
            0 => None,
            count => Some((count, library.collaging.options)),
        }
    }

    #[test]
    fn the_dialog_keeps_its_settings_and_makes_a_collage_of_the_photos_shown() {
        let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
        assert_eq!(library.collage(Msg::Open), Vec::<Cmd>::new());
        assert!(library.collaging.open);
        let square = Shape::ALL[3];
        let changes =
            [Msg::Style(Style::Pile), Msg::Shape(square), Msg::White(false), Msg::Spaced(false)];
        for msg in changes {
            assert_eq!(library.collage(msg), Vec::<Cmd>::new());
        }
        let options =
            CollageOptions { style: Style::Pile, shape: square, white: false, spaced: false };
        assert_eq!(made(&library), Some((2, options)));
        let commands = library.collage(Msg::Make);
        assert!(matches!(&commands[..], [Cmd::Collage(making)] if making.items.len() == 2));
        assert!(!library.collaging.open);
        assert_eq!(
            library.tasks.get(Kind::Collage).map(|task| task.name),
            Some("Making a collage")
        );
    }

    #[test]
    fn a_made_collage_joins_the_library_with_the_focus_on_it() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.tasks.start(Kind::Collage, 2);
        library.selected = [0, 1].into();
        let path = PathBuf::from("Collages/Collage.jpg");
        let facts = Facts::bare(path.clone(), MediaKind::Photo, ContentHash::from_bytes([9; 32]));
        library.collage(Msg::Made(Box::new(Ok(facts.clone()))));
        let at = library.catalog.find(&path).expect("added");
        assert_eq!((library.focus, library.selected.len()), (Some(at), 0));
        assert_eq!(library.overview.total, 3);
        let told = "Saved the collage as Collages/Collage.jpg.";
        assert_eq!((library.tasks.is_empty(), library.notice.as_deref()), (true, Some(told)));
        library.collage(Msg::Made(Box::new(Ok(facts))));
        assert_eq!(library.overview.total, 3);
        library.collage(Msg::Made(Box::new(Err("Disk full".into()))));
        assert_eq!(library.notice.as_deref(), Some("Disk full"));
    }

    #[test]
    fn the_chosen_photos_are_used_and_one_photo_is_not_enough() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
        let photo = |name: &str| library.catalog.find(std::path::Path::new(name)).expect("found");
        let [a, c] = ["a.jpg", "c.jpg"].map(photo);
        library.selected = [a, c].into();
        let names: Vec<PathBuf> = library.to_collage().into_iter().map(|i| i.relative).collect();
        assert_eq!(names, [PathBuf::from("c.jpg"), PathBuf::from("a.jpg")]);
        let mut lonely = super::super::testing::library(&["a.jpg"]);
        lonely.collage(Msg::Open);
        assert!(!lonely.collaging.open);
        assert_eq!(lonely.notice.as_deref(), Some("Choose two or more photos for a collage."));
        assert_eq!(lonely.collage(Msg::Make), Vec::<Cmd>::new());
        lonely.collage(Msg::Close);
    }

    #[test]
    fn nothing_is_made_while_busy_or_with_no_library() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.tasks.start(Kind::Organise, 0);
        library.collage(Msg::Open);
        assert!(!library.collaging.open);
        assert_eq!(library.notice.as_deref(), Some("Moving files has to finish first."));
        assert_eq!(library.collage(Msg::Make), Vec::<Cmd>::new());
        library.root = None;
        library.tasks.finish(Kind::Organise);
        library.collage(Msg::Open);
        assert!(!library.collaging.open);
        assert_eq!(MOST, 100);
    }
}
