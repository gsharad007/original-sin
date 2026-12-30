//! Which photos are taken to share, and what is said of the copies made
//! of them.

use std::path::PathBuf;

use sin_output::export::Format;

use crate::app::library::{Cmd, Library, tools::Purpose};
use crate::app::tasks::Kind;
use crate::text;

impl Library {
    /// What is shared, printed or put on a sheet: the photo in the viewer,
    /// else the chosen ones in the order shown, else every one shown.
    pub(in crate::app::library) fn taken(&self) -> Vec<usize> {
        match &self.viewer {
            Some(viewer) => vec![viewer.at],
            None if self.selected.is_empty() => self.shown.clone(),
            None => self.shown.iter().copied().filter(|at| self.selected.contains(at)).collect(),
        }
    }

    /// How many of these are videos that copies leave out: all of them,
    /// unless the files are copied as they are.
    fn left_out(&self, batch: &[usize]) -> usize {
        if self.format == Format::Original {
            return 0;
        }
        let entries = batch.iter().filter_map(|&at| self.catalog.get(at));
        entries.filter(|entry| entry.is_video()).count()
    }

    /// Why copies of none of these can be made to `what`, if none can.
    pub(in crate::app::library) fn nothing_to(
        &self,
        what: &str,
        batch: &[usize],
    ) -> Option<String> {
        let videos = self.left_out(batch);
        let why = || format!("There are no photos here to {what}.{}", without(videos));
        (batch.len() == videos).then(why)
    }

    /// Starts making copies of these, to say once done how many videos were
    /// left out.
    pub(in crate::app::library) fn start_copies(
        &mut self,
        batch: &[usize],
        (kind, command): (Kind, Cmd),
    ) -> Vec<Cmd> {
        let videos = self.left_out(batch);
        let started = self.start(kind, batch.len() - videos, command);
        if !started.is_empty() {
            self.tasks.note(kind, without(videos));
        }
        started
    }

    /// Ends the work, giving what is to be added to what is told of it.
    pub(in crate::app::library) fn finished_aside(&mut self, kind: Kind) -> String {
        let aside = self.tasks.get(kind).map(|task| task.aside.clone()).unwrap_or_default();
        self.tasks.finish(kind);
        aside
    }

    /// Asks for the folder to export to, if there is anything to export.
    pub(super) fn ask_export(&mut self) -> Vec<Cmd> {
        match self.nothing_to("export", &self.taken()) {
            Some(why) => {
                self.notice = Some(why);
                Vec::new()
            }
            None => vec![Cmd::PickFolder(Purpose::Export)],
        }
    }

    pub(super) fn start_export(
        &mut self,
        (root, folder): (PathBuf, PathBuf),
        batch: &[usize],
    ) -> Vec<Cmd> {
        let (items, options) = (self.export_items(batch), self.export_options(folder));
        self.start_copies(batch, (Kind::Export, Cmd::Export { root, items, options }))
    }

    /// What copies would be made of, and how, before any is made.
    #[must_use]
    pub fn copies_told(&self) -> String {
        let batch = self.taken();
        let videos = self.left_out(&batch);
        let count = batch.len() - videos;
        let all = self.viewer.is_none() && self.selected.is_empty();
        let whose = if all { "Copies of all shown" } else { "Copies" };
        format!("{whose}: {}.{}", self.made_how(count), without(videos))
    }

    /// How the export settings make copies of so many.
    fn made_how(&self, count: usize) -> String {
        let Some(name) = name(self.format) else { return as_they_are(count) };
        let options = self.export_options(PathBuf::new());
        let size = options.longest_side;
        let size = size.map(|side| format!("at most {side} pixels wide or high"));
        let size = size.unwrap_or_else(|| "in full size".to_owned());
        let mark = options.watermark.map(|mark| format!("marked \u{201c}{}\u{201d}", mark.text));
        let mark = mark.unwrap_or_else(|| "no watermark".to_owned());
        format!("{} as {name}, {size}, {mark}", text::photos(count))
    }
}

/// What a format is called; none for the original file.
const fn name(format: Format) -> Option<&'static str> {
    match format {
        Format::Jpeg { .. } => Some("JPEG"),
        Format::Avif { .. } => Some("AVIF"),
        Format::Png => Some("PNG"),
        Format::WebP => Some("WebP"),
        Format::Tiff => Some("TIFF"),
        Format::Original => None,
    }
}

fn as_they_are(count: usize) -> String {
    if count == 1 {
        return "1 file as it is, without edits".to_owned();
    }
    format!("{} files as they are, without edits", text::count(count))
}

/// What is said of so many videos left out, after a space; nothing of none.
fn without(videos: usize) -> String {
    if videos == 0 {
        return String::new();
    }
    let videos = text::count(videos);
    format!(
        " Videos left out: {videos}. To include them, choose \u{201c}Original file\u{201d} under \
            Share, Export settings."
    )
}

#[cfg(test)]
mod tests;
