//! Slideshow videos: a dialog for size, pace, fades, zoom and music, then a
//! video made from the chosen photos in the background, saved in the
//! library's Slideshows folder and added to the library.

use std::path::PathBuf;

use sin_library::sheet::SheetItem;
use sin_library::video::slideshow::{Size, SlideshowOptions};

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// A slideshow holds no more photos than this; past it, the first are used.
pub(crate) const MOST: usize = 1000;

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Close,
    Size(Size),
    Seconds(u32),
    Fade(bool),
    Zoom(bool),
    /// Ask for a music file.
    ChooseMusic,
    /// The music chosen, or none.
    Music(Option<PathBuf>),
    Make,
    /// The new video's path, once saved.
    Made(Result<PathBuf, String>),
}

/// The slideshow to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Showing {
    pub root: PathBuf,
    pub items: Vec<SheetItem>,
    pub options: SlideshowOptions,
}

/// The slideshow dialog, and the settings it keeps between slideshows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slideshowing {
    pub open: bool,
    pub options: SlideshowOptions,
}

impl Library {
    pub(super) fn slideshow(&mut self, msg: Msg) -> Vec<Cmd> {
        let options = &mut self.slideshowing.options;
        match msg {
            Msg::Size(size) => options.size = size,
            Msg::Seconds(seconds) => options.seconds = seconds,
            Msg::Fade(fade) => options.fade = fade,
            Msg::Zoom(zoom) => options.zoom = zoom,
            Msg::Music(music) => options.music = music,
            Msg::ChooseMusic => return vec![Cmd::PickMusic],
            Msg::Open => self.open_slideshow(),
            Msg::Close => self.slideshowing.open = false,
            Msg::Make => return self.make_slideshow(),
            Msg::Made(made) => return self.made_slideshow(made),
        }
        Vec::new()
    }

    fn open_slideshow(&mut self) {
        if self.root.is_none() {
            return;
        }
        if let Some(why) = self.tasks.why_not(Kind::Slideshow) {
            self.notice = Some(why);
        } else if self.slideshow_photos().is_empty() {
            self.notice = Some("There are no photos here for a slideshow.".to_owned());
        } else {
            self.slideshowing.open = true;
        }
    }

    /// The photos for a slideshow: the chosen ones in the order shown, or
    /// every one shown when fewer than two are chosen; never videos.
    pub fn slideshow_photos(&self) -> Vec<usize> {
        self.shown_or_chosen(MOST)
    }

    fn make_slideshow(&mut self) -> Vec<Cmd> {
        self.slideshowing.open = false;
        let Some(root) = self.root.clone() else { return Vec::new() };
        let items = self.sheet_items(&self.slideshow_photos());
        if items.is_empty() {
            return Vec::new();
        }
        let options = self.slideshowing.options.clone();
        let total = items.len() + usize::from(options.music.is_some());
        self.start(Kind::Slideshow, total, Cmd::Slideshow(Showing { root, items, options }))
    }

    /// Tells where the slideshow was saved and reads the library again to
    /// show it.
    fn made_slideshow(&mut self, made: Result<PathBuf, String>) -> Vec<Cmd> {
        self.tasks.finish(Kind::Slideshow);
        match made {
            Ok(path) => {
                let root = self.root.as_deref();
                let shown = root.and_then(|root| path.strip_prefix(root).ok()).unwrap_or(&path);
                self.notice = Some(format!("Saved the slideshow as {}.", shown.display()));
                self.read_again()
            }
            Err(why) => {
                self.notice = Some(why);
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::app::library::testing::library;

    /// The library with its dialog open and every setting changed.
    fn set_up(library: &mut Library) -> SlideshowOptions {
        assert_eq!(library.slideshow(Msg::Open), Vec::<Cmd>::new());
        assert!(library.slideshowing.open);
        let (tall, music) = (Size::ALL[3], PathBuf::from("/music/tune.mp3"));
        let changes = [Msg::Size(tall), Msg::Seconds(6), Msg::Fade(false), Msg::Zoom(false)];
        for msg in changes.into_iter().chain([Msg::Music(Some(music.clone()))]) {
            assert_eq!(library.slideshow(msg), Vec::<Cmd>::new());
        }
        assert_eq!(library.slideshow(Msg::ChooseMusic), [Cmd::PickMusic]);
        SlideshowOptions { size: tall, seconds: 6, fade: false, zoom: false, music: Some(music) }
    }

    #[test]
    fn the_dialog_keeps_its_settings_and_makes_a_slideshow_of_the_photos_shown() {
        let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
        let options = set_up(&mut library);
        let commands = library.slideshow(Msg::Make);
        let [Cmd::Slideshow(showing)] = &commands[..] else { panic!("{commands:?}") };
        assert_eq!((showing.items.len(), &showing.options), (2, &options));
        assert!(!library.slideshowing.open);
        let task = library.tasks.get(Kind::Slideshow).map(|task| (task.name, task.total));
        assert_eq!(task, Some(("Making a slideshow video", 3)), "two photos, then the music");
    }

    #[test]
    fn a_made_slideshow_is_told_and_the_library_read_again() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.tasks.start(Kind::Slideshow, 2);
        let root = library.root.clone().expect("a library");
        let path = root.join("Slideshows").join("Slideshow.mp4");
        let commands = library.slideshow(Msg::Made(Ok(path)));
        assert!(matches!(&commands[..], [Cmd::Open { root: read }] if *read == root));
        let told = Path::new("Slideshows").join("Slideshow.mp4").display().to_string();
        assert_eq!(library.notice, Some(format!("Saved the slideshow as {told}.")));
        assert!(library.tasks.get(Kind::Slideshow).is_none());
        let failed = library.slideshow(Msg::Made(Err("Making a slideshow needs ffmpeg.".into())));
        assert_eq!(failed, Vec::<Cmd>::new());
        assert_eq!(library.notice.as_deref(), Some("Making a slideshow needs ffmpeg."));
    }

    #[test]
    fn nothing_is_made_without_photos_while_busy_or_with_no_library() {
        let mut videos = library(&["a.mp4"]);
        videos.slideshow(Msg::Open);
        assert!(!videos.slideshowing.open);
        assert_eq!(videos.notice.as_deref(), Some("There are no photos here for a slideshow."));
        assert_eq!(videos.slideshow(Msg::Make), Vec::<Cmd>::new());
        let mut library = library(&["a.jpg"]);
        library.tasks.start(Kind::Organise, 0);
        library.slideshow(Msg::Open);
        assert!(!library.slideshowing.open);
        assert_eq!(library.notice.as_deref(), Some("Moving files has to finish first."));
        library.tasks.finish(Kind::Organise);
        library.root = None;
        library.slideshow(Msg::Open);
        assert!(!library.slideshowing.open);
        assert_eq!(library.slideshow(Msg::Make), Vec::<Cmd>::new());
        library.slideshow(Msg::Close);
    }
}
