//! The slideshow video dialog: size, how long each photo shows, fades,
//! zoom and music, with how long the video will be.

use eframe::egui::{self, Id, Modal, RichText};
use sin_library::video::slideshow::{FOLDER, SECONDS, Size, SlideshowOptions};

use super::{consume_enter, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::slideshow::Msg as Slideshow;

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    if !library.slideshowing.open {
        return Vec::new();
    }
    let count = library.slideshow_photos().len();
    let options = &library.slideshowing.options;
    let shown = Modal::new(Id::unique("slideshow")).show(ui.ctx(), |ui| dialog(count, options, ui));
    let close = shown.should_close();
    let mut picked = shown.inner;
    if consume_enter(ui) {
        picked.push(Slideshow::Make.into());
    }
    if close {
        picked.push(Slideshow::Close.into());
    }
    picked
}

fn dialog(count: usize, options: &SlideshowOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(440.0);
    let title = format!("Slideshow video of {count} photo{}", if count == 1 { "" } else { "s" });
    ui.label(RichText::new(title).strong().size(16.0));
    ui.add_space(6.0);
    let mut picked = settings(options, ui);
    picked.extend(music(options, ui));
    ui.add_space(4.0);
    ui.label(muted(format!(
        "About {} long. Saved as a video in the library's {FOLDER} folder; the photos stay \
            as they are.",
        length(count, options.seconds)
    )));
    ui.add_space(10.0);
    picked.extend(buttons(ui));
    picked
}

/// A row of choices; whichever is clicked.
pub(super) fn row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    (choices, now): (&[(String, T)], T),
) -> Option<T> {
    ui.horizontal(|ui| {
        ui.label(label);
        let clicked = choices.iter().map(|(name, value)| {
            ui.selectable_label(*value == now, name).clicked().then_some(*value)
        });
        clicked.collect::<Vec<_>>().into_iter().flatten().next()
    })
    .inner
}

fn settings(options: &SlideshowOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    let sizes: Vec<(String, Size)> = Size::ALL.iter().map(|s| (s.name.to_owned(), *s)).collect();
    let paces: Vec<(String, u32)> = SECONDS.iter().map(|&s| (format!("{s} s"), s)).collect();
    let mut picked: Vec<Msg> = [
        row(ui, "Size", (&sizes, options.size)).map(|size| Slideshow::Size(size).into()),
        row(ui, "Each photo", (&paces, options.seconds)).map(|s| Slideshow::Seconds(s).into()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (mut fade, mut zoom) = (options.fade, options.zoom);
    let fading = ui.checkbox(&mut fade, "Fade from one photo to the next");
    picked.extend(fading.changed().then(|| Slideshow::Fade(fade).into()));
    let zooming = ui.checkbox(&mut zoom, "Zoom in and out slowly");
    picked.extend(zooming.changed().then(|| Slideshow::Zoom(zoom).into()));
    picked
}

/// The music chosen, with buttons to choose some or go without.
pub(super) fn music(options: &SlideshowOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        ui.label("Music");
        let name = options.music.as_ref().and_then(|music| music.file_name());
        ui.label(name.map_or_else(|| "None".to_owned(), |n| n.to_string_lossy().into_owned()));
        let choose = ui.button("Choose\u{2026}").clicked().then(|| Slideshow::ChooseMusic.into());
        let quiet = options.music.is_some() && ui.button("No music").clicked();
        [choose, quiet.then(|| Slideshow::Music(None).into())].into_iter().flatten().collect()
    })
    .inner
}

/// How long the video is, as minutes and seconds.
fn length(count: usize, seconds: u32) -> String {
    let total = u64::try_from(count).unwrap_or(u64::MAX).saturating_mul(u64::from(seconds));
    format!("{}:{:02}", total / 60, total % 60)
}

fn buttons(ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let make = ui.button("Make video").clicked().then(|| Slideshow::Make.into());
        let close = ui.button("Cancel").clicked().then(|| Slideshow::Close.into());
        [make, close].into_iter().flatten().collect()
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_length_is_told_in_minutes_and_seconds() {
        assert_eq!([length(3, 4), length(25, 6), length(0, 8)], ["0:12", "2:30", "0:00"]);
    }
}
