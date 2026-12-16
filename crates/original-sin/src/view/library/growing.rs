//! Watch them grow: the button on a person's photos, the Tools menu of
//! people, and the dialog for the video's size, pace, blending, dates and
//! music, with how long it will be.

use eframe::egui::{self, RichText};
use sin_catalog::Collection;
use sin_library::video::grow::{GrowOptions, Pace};
use sin_library::video::slideshow::{FOLDER, Size};

use super::movie::{music, row};
use super::{button_row, dialog_over, minutes, muted};
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::growing::Msg as Growing;
use sin_cast::SaturatingFrom;

/// What the button and menu say over them.
const HOVER: &str = "Makes a video of one person through the years: a photo from each day \
                        their face is named, oldest first, each turned and scaled so their eyes \
                        stay in one place.";

/// While one person's photos are shown: a video of them growing up.
pub(super) fn button(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let Collection::Person(name) = &library.collection else { return None };
    let clicked = ui.button(format!("\u{25b6} Watch {name} grow")).on_hover_text(HOVER).clicked();
    clicked.then(|| Growing::Open(name.clone()).into())
}

/// The people named in two or more photos, to watch one of them grow.
pub(super) fn menu(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let people: Vec<&String> =
        library.overview.people.iter().filter(|(_, n)| *n >= 2).map(|(name, _)| name).collect();
    if people.is_empty() {
        return Vec::new();
    }
    let shown = ui.menu_button("Watch someone grow", |ui| {
        let clicked = people.iter().filter(|name| ui.button(name.as_str()).clicked());
        clicked.map(|name| Growing::Open((*name).clone()).into()).collect::<Vec<Msg>>()
    });
    shown.response.on_hover_text(HOVER);
    shown.inner.unwrap_or_default()
}

pub(super) fn show(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(person) = &library.growing.person else { return Vec::new() };
    let ends = (Some(Growing::Make.into()), Growing::Close.into());
    dialog_over((ui, "growing"), ends, |ui| dialog(library, person, ui))
}

fn dialog(library: &Library, person: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(440.0);
    ui.label(RichText::new(format!("Watch {person} grow")).strong().size(16.0));
    ui.label(muted(span(library)));
    ui.add_space(6.0);
    let mut picked = settings(&library.growing.options, ui);
    picked.extend(music(&library.slideshowing.options, ui));
    ui.add_space(4.0);
    ui.label(muted(format!(
        "About {} long. Saved as a video in the library's {FOLDER} folder; the photos stay \
            as they are.",
        clock(library.growing_seconds())
    )));
    ui.add_space(10.0);
    picked.extend(buttons(ui));
    picked
}

/// How many photos, and from when to when.
fn span(library: &Library) -> String {
    let photos = &library.growing.photos;
    let (Some(first), Some(last)) = (photos.first(), photos.last()) else { return String::new() };
    let count = crate::text::photos(photos.len());
    format!("{count}, one a day at most, from {} to {}", first.when(), last.when())
}

fn settings(options: &GrowOptions, ui: &mut egui::Ui) -> Vec<Msg> {
    let sizes: Vec<(String, Size)> = Size::ALL.iter().map(|s| (s.name.to_owned(), *s)).collect();
    let paces: Vec<(String, Pace)> = Pace::ALL.iter().map(|p| (p.name.to_owned(), *p)).collect();
    let mut picked: Vec<Msg> = [
        row(ui, "Size", (&sizes, options.size)).map(|size| Growing::Size(size).into()),
        row(ui, "Pace", (&paces, options.pace)).map(|pace| Growing::Pace(pace).into()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (mut blend, mut dates) = (options.blend, options.dates);
    let blending = ui.checkbox(&mut blend, "Melt each face into the next");
    picked.extend(blending.changed().then(|| Growing::Blend(blend).into()));
    let dating = ui.checkbox(&mut dates, "Show the month and year");
    picked.extend(dating.changed().then(|| Growing::Dates(dates).into()));
    picked
}

/// Seconds as minutes and seconds, to the nearest second.
fn clock(seconds: f64) -> String {
    minutes(u64::saturating_from(seconds.max(0.0).round()))
}

fn buttons(ui: &mut egui::Ui) -> Vec<Msg> {
    button_row(ui, [("Make video", Growing::Make.into()), ("Cancel", Growing::Close.into())])
}

#[cfg(test)]
mod tests {
    use eframe::egui::FontId;

    use super::*;

    #[test]
    fn the_length_is_told_to_the_nearest_second() {
        assert_eq!([clock(3.6), clock(125.4), clock(0.0)], ["0:04", "2:05", "0:00"]);
    }

    #[test]
    fn the_button_draws_with_the_fonts_there_are() {
        let ctx = egui::Context::default();
        let font = FontId::proportional(14.0);
        assert!(ctx.fonts_mut(|fonts| fonts.has_glyphs(&font, "\u{25b6} Watch Ana grow")));
    }
}
