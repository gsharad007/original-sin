//! Watch them grow: a video of one person through the years.
//!
//! A dialog sets its size, pace, blending, dates and music; the video is
//! made in the background with their eyes kept in one place, saved in the
//! library's Slideshows folder and added to the library.

use std::iter;
use std::path::PathBuf;

use sin_catalog::growing;
use sin_video::grow::{self, GrowOptions, Grown, Pace};
use sin_video::slideshow::Size;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Open the dialog for the person named.
    Open(String),
    Close,
    Size(Size),
    Pace(Pace),
    Blend(bool),
    Dates(bool),
    Make,
    /// The new video's path, once saved.
    Made(Result<PathBuf, String>),
}

/// The dialog, with the person and their photos while it is open, and the
/// settings it keeps between videos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Growing {
    pub person: Option<String>,
    pub photos: Vec<growing::Grown>,
    pub options: GrowOptions,
}

/// The video to make: whose, their photos oldest first, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Making {
    pub root: PathBuf,
    pub person: String,
    pub photos: Vec<Grown>,
    pub options: GrowOptions,
    pub music: Option<PathBuf>,
}

impl Growing {
    /// Closes the dialog, keeping its settings.
    pub fn close(&mut self) {
        self.person = None;
        self.photos.clear();
    }
}

impl Library {
    pub(super) fn grow(&mut self, msg: Msg) -> Vec<Cmd> {
        let options = &mut self.growing.options;
        match msg {
            Msg::Size(size) => options.size = size,
            Msg::Pace(pace) => options.pace = pace,
            Msg::Blend(blend) => options.blend = blend,
            Msg::Dates(dates) => options.dates = dates,
            Msg::Open(person) => self.open_growing(person),
            Msg::Close => self.growing.close(),
            Msg::Make => return self.make_growing(),
            Msg::Made(made) => return self.made_growing(made),
        }
        Vec::new()
    }

    fn open_growing(&mut self, person: String) {
        if self.root.is_none() {
            return;
        }
        if let Some(why) = self.tasks.why_not(Kind::Grow) {
            self.notice = Some(why);
            return;
        }
        let photos = growing::photos(self.catalog.entries(), &person);
        if photos.len() < 2 {
            self.notice = Some(format!(
                "Watching {person} grow needs their face marked in photos from at least two \
                    days: find faces under Tools, then name theirs."
            ));
            return;
        }
        self.growing.photos = photos;
        self.growing.person = Some(person);
    }

    /// The photo as the video shows it, with when it was taken and how old
    /// they were then, if that is known.
    fn grown(&self, person: &str, grown: &growing::Grown) -> Option<Grown> {
        let item = self.sheet_items(&[grown.at]).into_iter().next()?;
        let age = grown.days().and_then(|days| self.catalog.albums.age(person, days));
        let when = iter::once(grown.when()).chain(age).collect::<Vec<_>>().join(" \u{b7} ");
        Some(Grown { item, face: grown.face, when })
    }

    fn make_growing(&mut self) -> Vec<Cmd> {
        let Some(person) = self.growing.person.take() else { return Vec::new() };
        let Some(root) = self.root.clone() else { return Vec::new() };
        let photos = std::mem::take(&mut self.growing.photos);
        let photos: Vec<Grown> =
            photos.iter().filter_map(|grown| self.grown(&person, grown)).collect();
        let options = self.growing.options;
        let music = self.slideshowing.options.music.clone();
        let total = grow::steps(photos.len(), options.pace) + usize::from(music.is_some());
        let making = Making { root, person, photos, options, music };
        self.start(Kind::Grow, total, Cmd::Grow(Box::new(making)))
    }

    /// Tells where the video was saved and reads the library again to
    /// show it.
    fn made_growing(&mut self, made: Result<PathBuf, String>) -> Vec<Cmd> {
        self.made_video((Kind::Grow, "video"), made)
    }

    /// How long the video will be, in seconds.
    pub fn growing_seconds(&self) -> f64 {
        let options = &self.growing.options;
        let slides = grow::steps(self.growing.photos.len(), options.pace);
        options.pace.seconds() * f64::from(u32::try_from(slides).unwrap_or(u32::MAX))
    }
}

#[cfg(test)]
mod tests;
