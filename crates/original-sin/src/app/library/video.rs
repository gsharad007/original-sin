//! A video in the viewer: playing it, and marking the part to keep as a
//! trimmed copy beside it. The video itself is never changed.

use std::path::PathBuf;

use sin_catalog::Entry;
use sin_core::ContentHash;
use sin_video::trim::{Cut, STOPPED};

use super::{Cmd, Library};
use crate::app::tasks::Kind;
use sin_cast::SaturatingFrom;

/// One end of the part to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// What the user has said about playing and trimming videos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    /// The video the marks are on, by its path in the library.
    pub marked: Option<PathBuf>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub cut: Cut,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    /// Play from this many seconds in.
    Play(f64),
    Pause,
    Seek(f64),
    Mute(bool),
    Mark(End, f64),
    Unmark,
    Cut(Cut),
    /// Save the marked part of a video this many seconds long.
    Trim(f64),
    Trimmed(Result<PathBuf, String>),
}

/// A trim to make in the background: the part of `path` (in the library
/// at `root`, holding `content`) between `span`'s seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Trimming {
    pub root: PathBuf,
    pub path: PathBuf,
    pub content: ContentHash,
    pub span: (f64, f64),
    pub cut: Cut,
}

/// Trims count their progress in tenths of a second.
#[must_use]
pub(crate) fn tenths(seconds: f64) -> usize {
    usize::saturating_from((seconds.max(0.0) * 10.0).round())
}

impl Video {
    /// What is kept from one library to the next: the sound and the way of
    /// cutting, not the marks.
    #[must_use]
    pub fn kept(&self) -> Self {
        Self { muted: self.muted, cut: self.cut, ..Self::default() }
    }
}

impl Library {
    pub(super) fn video(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Play(from) => {
                self.video_in_view().map(|path| Cmd::Play { path, from }).into_iter().collect()
            }
            Msg::Pause => vec![Cmd::Pause],
            Msg::Seek(at) => {
                self.video_in_view().map(|path| Cmd::Seek { path, at }).into_iter().collect()
            }
            Msg::Mute(muted) => {
                self.video.muted = muted;
                vec![Cmd::Mute(muted)]
            }
            Msg::Mark(end, at) => self.no_command(|library| library.mark(end, at)),
            Msg::Unmark => {
                self.no_command(|library| (library.video.start, library.video.end) = (None, None))
            }
            Msg::Cut(cut) => self.no_command(|library| library.video.cut = cut),
            Msg::Trim(length) => self.trim(length),
            Msg::Trimmed(result) => self.trimmed(result),
        }
    }

    fn viewed_video(&self) -> Option<&Entry> {
        self.catalog.get(self.viewer.as_ref()?.at).filter(|entry| entry.is_video())
    }

    /// The video in the viewer, by its full path, for the player.
    pub fn video_in_view(&self) -> Option<PathBuf> {
        Some(self.root.as_ref()?.join(self.viewed_video()?.path()))
    }

    /// Where the part to keep of the video in the viewer starts and ends,
    /// as marked.
    pub fn marks(&self) -> (Option<f64>, Option<f64>) {
        let here = self
            .viewed_video()
            .is_some_and(|entry| self.video.marked.as_deref() == Some(entry.path()));
        if here { (self.video.start, self.video.end) } else { (None, None) }
    }

    /// Marks one end; marks on another video are let go.
    fn mark(&mut self, end: End, at: f64) {
        let Some(path) = self.viewed_video().map(|entry| entry.path().to_path_buf()) else {
            return;
        };
        if self.video.marked.as_ref() != Some(&path) {
            (self.video.start, self.video.end) = (None, None);
            self.video.marked = Some(path);
        }
        let at = Some(at.max(0.0));
        match end {
            End::Start => self.video.start = at,
            End::End => self.video.end = at,
        }
    }

    /// Saves the marked part, from the start if no start is marked and to
    /// the end if no end is.
    fn trim(&mut self, length: f64) -> Vec<Cmd> {
        let viewed = self.viewed_video();
        let viewed = viewed.map(|entry| (entry.path().to_path_buf(), entry.facts.content));
        let (Some(root), Some((path, content))) = (self.root.clone(), viewed) else {
            return Vec::new();
        };
        let (start, end) = self.marks();
        let span = (start.unwrap_or(0.0), end.unwrap_or(length).min(length.max(0.0)));
        if span.1 - span.0 < 0.1 {
            self.notice =
                Some("Mark where the part to keep starts, before where it ends.".to_owned());
            return Vec::new();
        }
        let trimming = Trimming { root, path, content, span, cut: self.video.cut };
        self.start(Kind::Trim, tenths(span.1 - span.0), Cmd::Trim(trimming))
    }

    fn trimmed(&mut self, result: Result<PathBuf, String>) -> Vec<Cmd> {
        self.tasks.finish(Kind::Trim);
        match result {
            Ok(path) => {
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                self.notice = Some(format!("Saved the part kept as {name}, beside the video."));
                (self.video.start, self.video.end) = (None, None);
                self.read_again()
            }
            Err(why) if why == STOPPED => {
                self.notice = Some("Stopped trimming; nothing was saved.".to_owned());
                Vec::new()
            }
            Err(why) => {
                self.notice = Some(format!("Could not trim the video: {why}"));
                Vec::new()
            }
        }
    }
}

impl Library {
    /// Reads the library again to show a new copy or folder, now or once
    /// the work in the way is done. What was said of it stays on screen.
    pub(super) fn read_again(&mut self) -> Vec<Cmd> {
        let busy = self.tasks.is_running(Kind::Open) || self.tasks.clash(Kind::Open).is_some();
        match self.root.clone() {
            Some(root) if !busy => self.open(root),
            _ => {
                self.noticed = true;
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests;
