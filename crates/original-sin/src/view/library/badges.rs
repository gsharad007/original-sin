//! The small marks on a thumbnail: what was said of the photo, and what the
//! library makes of it.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Vec2, vec2};
use sin_catalog::{Entry, Flag, Label, Meta, Part, stacks};

use super::copies;
use crate::app::library::Library;
use crate::theme;

/// A mark's place, words and colour.
type Mark = (Corner, String, Color32);

/// Where on the photo a mark goes, and how far in from there.
type Corner = (Align2, Vec2);

const LOVED: Corner = (Align2::RIGHT_TOP, vec2(-8.0, 5.0));
const FLAGGED: Corner = (Align2::LEFT_TOP, vec2(32.0, 5.0));
const RATED: Corner = (Align2::LEFT_BOTTOM, vec2(8.0, -7.0));
const PLAYS: Corner = (Align2::RIGHT_BOTTOM, vec2(-8.0, -7.0));
const AWAY: Corner = (Align2::CENTER_BOTTOM, vec2(0.0, -7.0));
const STACK: Corner = (Align2::CENTER_TOP, vec2(0.0, 5.0));

const LOVE: Color32 = Color32::from_rgb(244, 63, 94);
const STARS: Color32 = Color32::from_rgb(251, 191, 36);

/// Draws every mark the photo at `at` has.
pub(super) fn show(library: &Library, at: usize, painter: &egui::Painter, image: Rect) {
    let Some(entry) = library.catalog.get(at) else { return };
    let marks = said(&entry.meta).into_iter().chain(found(library, at, entry));
    for mark in marks.flatten() {
        draw(painter, image, mark);
    }
    if let Some(label) = entry.meta.label {
        painter.rect_filled(stripe(image), 0.0, label_color(label));
    }
}

/// Where a colour label shows, along the photo's lower edge.
fn stripe(image: Rect) -> Rect {
    Rect::from_min_max(image.left_bottom() - vec2(0.0, 4.0), image.max)
}

/// The marks for what the user said of the photo.
fn said(meta: &Meta) -> [Option<Mark>; 3] {
    let stars = usize::from(meta.rating.stars());
    [
        meta.favorite.then(|| (LOVED, "\u{2665}".to_owned(), LOVE)),
        flag_mark(meta.flag).map(|(sign, colour)| (FLAGGED, sign.to_owned(), colour)),
        (stars > 0).then(|| (RATED, "\u{2605}".repeat(stars), STARS)),
    ]
}

/// The marks for what the photo is: on a disk not plugged in, a video, the
/// best of a burst or a copy, and what its stack keeps under it.
fn found(library: &Library, at: usize, entry: &Entry) -> [Option<Mark>; 3] {
    let away = library.is_away(entry.path());
    [
        away.then(|| (AWAY, "Away".to_owned(), Color32::WHITE)),
        standing(library, at, entry),
        stack_mark(library, at).map(|kept| (STACK, kept.to_owned(), Color32::WHITE)),
    ]
}

/// Whether it is a video, and the best of its group or what it is to a
/// better one.
fn standing(library: &Library, at: usize, entry: &Entry) -> Option<Mark> {
    let best = library.best_shots.contains(&at);
    let kin = library.kin_shown(at).map(copies::mark).filter(|_| !best);
    let plays = entry.is_video().then_some("\u{25b6}");
    let signs = [plays, best.then_some("Best"), kin].into_iter().flatten().collect::<Vec<_>>();
    let colour = if best { theme::ACCENT } else { Color32::WHITE };
    (!signs.is_empty()).then(|| (PLAYS, signs.join(" "), colour))
}

/// Draws a mark on a dark ground, so that it shows on any photo.
fn draw(painter: &egui::Painter, image: Rect, ((corner, inward), text, color): Mark) {
    let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), color);
    let place = corner.anchor_size(corner.pos_in_rect(&image) + inward, galley.size());
    painter.rect_filled(place.expand2(vec2(4.0, 1.0)), 6.0, Color32::from_black_alpha(130));
    painter.galley(place.min, galley, color);
}

/// What a stacked photo keeps under it: its RAW, its Live Photo's video
/// or both.
fn stack_mark(library: &Library, at: usize) -> Option<&'static str> {
    if library.separate_pairs {
        return None;
    }
    let parts = library.catalog.stacks().partners(at).iter();
    let parts = parts.filter_map(|&partner| library.catalog.get(partner).and_then(stacks::part));
    let parts: Vec<Part> = parts.collect();
    let kept = STACKED.into_iter().find(|(both, _)| both.iter().all(|part| parts.contains(part)));
    kept.map(|(_, name)| name)
}

const STACKED: [(&[Part], &str); 3] =
    [(&[Part::Raw, Part::Live], "RAW+LIVE"), (&[Part::Raw], "RAW"), (&[Part::Live], "LIVE")];

const fn flag_mark(flag: Flag) -> Option<(&'static str, Color32)> {
    match flag {
        Flag::Picked => Some(("\u{2691}", Color32::from_rgb(52, 211, 153))),
        Flag::Rejected => Some(("\u{2716}", theme::DANGER)),
        Flag::Unflagged => None,
    }
}

pub(crate) const fn label_color(label: Label) -> Color32 {
    match label {
        Label::Red => Color32::from_rgb(239, 68, 68),
        Label::Yellow => Color32::from_rgb(234, 179, 8),
        Label::Green => Color32::from_rgb(34, 197, 94),
        Label::Blue => Color32::from_rgb(59, 130, 246),
        Label::Purple => Color32::from_rgb(168, 85, 247),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stack_is_marked_by_what_it_keeps_under_its_photo() {
        use crate::app::library::testing::library;
        let mut library = library(&["a.jpg", "a.cr3", "b.jpg", "b.mov", "c.dng", "c.jpg", "c.mov"]);
        let find = |library: &Library, name: &str| {
            library.catalog.find(std::path::Path::new(name)).expect(name)
        };
        let marks = ["a.jpg", "b.jpg", "c.jpg", "a.cr3"]
            .map(|name| stack_mark(&library, find(&library, name)));
        assert_eq!(marks, [Some("RAW"), Some("LIVE"), Some("RAW+LIVE"), None]);
        library.separate_pairs = true;
        assert_eq!(stack_mark(&library, find(&library, "a.jpg")), None);
    }
}
