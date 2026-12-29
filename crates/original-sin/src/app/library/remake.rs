//! Making a file again from its originals and what it says of how it was
//! made: a dialog tells what would be made of what, and makes it on a yes.
//!
//! The originals are found by the hash of their bytes, wherever they are
//! in the library now and whatever they are called. What is made is a new
//! file; neither the originals nor the file made before are changed.

use std::path::{Path, PathBuf};

use sin_core::ContentHash;
use sin_library::Told;
use sin_video::slideshow;

use super::{Cmd, Library};

mod plan;
mod ways;

const CHOOSE: &str = "Choose a file made here: a copy, contact sheet, PDF, collage, panorama, \
    merged photo, split print or video.";
const READING: &str = "Reading how it was made\u{2026}";
const SILENT: &str = "This file does not say how it was made: it is an original, or was made \
    elsewhere or before the app kept such records.";
const OTHER: &str = "That is not the music it was made with.";

#[derive(Debug)]
pub enum Msg {
    /// Open the dialog, on the file in view if there is one.
    Open,
    Close,
    /// Ask for a file, which may be outside the library.
    Choose,
    /// What the file says of itself.
    Read(Box<Found>),
    /// Ask for the music the file was made with.
    FindMusic,
    /// The music chosen, and the hash of its bytes.
    Heard(PathBuf, ContentHash),
    Make,
}

/// The file to read, if it is known, and the music that may belong to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub file: Option<PathBuf>,
    pub music: Option<PathBuf>,
}

/// What was read of a file, and its music if it is the one asked about.
#[derive(Debug)]
pub struct Found {
    pub file: PathBuf,
    pub told: Result<Option<Told>, String>,
    pub music: Option<PathBuf>,
}

/// The dialog: the file, what it says, and whether it can be made again.
#[derive(Debug, PartialEq, Eq)]
pub struct Remaking {
    pub file: Option<PathBuf>,
    pub told: Option<Told>,
    pub music: Option<PathBuf>,
    /// Where what is made goes, or why it cannot be made yet.
    pub ready: Result<String, String>,
}

impl Remaking {
    /// The dialog on this file, or on none yet.
    fn on(file: Option<PathBuf>) -> Self {
        let why = if file.is_some() { READING } else { CHOOSE };
        Self { file, told: None, music: None, ready: Err(why.to_owned()) }
    }

    /// The dialog on what was read of a file.
    fn read(Found { file, told, music }: Found) -> Self {
        let (told, why) = match told {
            Ok(told) => (told, SILENT.to_owned()),
            Err(why) => (None, why),
        };
        Self { file: Some(file), told, music, ready: Err(why) }
    }

    fn is_reading(&self) -> bool {
        self.ready.as_ref().err().is_some_and(|why| why == READING)
    }

    /// Whether what this file says is to be shown: while one is being read,
    /// a late answer about another is not.
    fn awaits(&self, file: &Path) -> bool {
        self.file.as_deref() == Some(file) || !self.is_reading()
    }

    /// The music it was made with, by name, while that is still to be found.
    pub fn wants_music(&self) -> Option<&str> {
        let (_, music) = slideshow::parts(&self.told.as_ref()?.making);
        music.filter(|_| self.music.is_none()).map(|music| music.name.as_str())
    }

    /// Takes the music if it is the one it was made with.
    fn hear(&mut self, music: PathBuf, content: ContentHash) {
        let told = self.told.as_ref();
        let known = told.and_then(|told| slideshow::parts(&told.making).1);
        if known.is_some_and(|known| known.content == content) {
            self.music = Some(music);
        }
    }
}

impl Library {
    pub(super) fn remake(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Open => return self.open_remake(),
            Msg::Close => self.remaking = None,
            Msg::Choose => return self.choose_made(),
            Msg::Read(found) => self.took_record(*found),
            Msg::FindMusic => return vec![Cmd::FindMusic],
            Msg::Heard(music, content) => self.heard(music, content),
            Msg::Make => return self.make_again(),
        }
        Vec::new()
    }

    /// Opens the dialog and reads the file in view.
    fn open_remake(&mut self) -> Vec<Cmd> {
        let Some(root) = &self.root else { return Vec::new() };
        let current = self.current().and_then(|at| self.catalog.get(at));
        let file = current.map(|entry| root.join(entry.path()));
        self.remaking = Some(Remaking::on(file.clone()));
        file.map(|file| Cmd::ReadMaking(self.asking(Some(file)))).into_iter().collect()
    }

    /// Asks for a file, and waits no longer for the one being read.
    fn choose_made(&mut self) -> Vec<Cmd> {
        if let Some(remaking) = self.remaking.as_mut().filter(|remaking| remaking.is_reading()) {
            *remaking = Remaking::on(None);
        }
        vec![Cmd::PickMade(self.asking(None))]
    }

    /// The file to read, and the music last chosen for a slideshow, which
    /// may be what it was made with.
    fn asking(&self, file: Option<PathBuf>) -> Asking {
        Asking { file, music: self.slideshowing.options.music.clone() }
    }

    fn took_record(&mut self, found: Found) {
        let awaited = self.remaking.as_ref().is_some_and(|remaking| remaking.awaits(&found.file));
        if awaited {
            self.remaking = Some(self.weighed(Remaking::read(found)));
        }
    }

    fn heard(&mut self, music: PathBuf, content: ContentHash) {
        let Some(mut remaking) = self.remaking.take() else { return };
        remaking.hear(music, content);
        let mut weighed = self.weighed(remaking);
        if weighed.wants_music().is_some() {
            weighed.ready = Err(OTHER.to_owned());
        }
        self.remaking = Some(weighed);
    }

    /// The same, saying whether the file can be made again now.
    fn weighed(&self, remaking: Remaking) -> Remaking {
        let Some((file, told)) = remaking.file.as_ref().zip(remaking.told.as_ref()) else {
            return remaking;
        };
        let ready = self.plan((file, told), remaking.music.as_deref()).map(|plan| plan.place);
        Remaking { ready, ..remaking }
    }

    /// Starts making the file again, by what is in the library now.
    fn make_again(&mut self) -> Vec<Cmd> {
        let Some(remaking) = self.remaking.take() else { return Vec::new() };
        let known = remaking.file.as_ref().zip(remaking.told.as_ref());
        let plan = known.map(|known| self.plan((known.0, known.1), remaking.music.as_deref()));
        if let Some(Ok(plan)) = plan {
            return self.start(plan.kind, plan.total, plan.command);
        }
        self.remaking = Some(self.weighed(remaking));
        Vec::new()
    }
}

/// The file's name.
pub(crate) fn name_of(file: &Path) -> String {
    file.file_name().unwrap_or(file.as_os_str()).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
