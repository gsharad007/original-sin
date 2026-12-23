//! Sort through: the bar over the photo while sorting, a drag to swipe it
//! away, and what was sorted at the end.

use eframe::egui::{self, Align2, Color32, FontId, Id, Modal, ProgressBar, Rect, RichText, Vec2};

use super::muted;
use crate::app::Msg;
use crate::app::library::sorting::{Choice, Msg as Sort, Sorting};
use crate::app::library::{Library, Viewer, Zoom, viewer};
use crate::text;
use crate::view::keys;
use sin_cast::NearestFrom;

const KEEP: Color32 = Color32::from_rgb(52, 211, 153);
const FAVOURITE: Color32 = Color32::from_rgb(244, 63, 94);

/// How far, as a share of the photo's pane, a drag must go to decide.
const SWIPE: f32 = 0.2;

/// Each choice's button, colour, word on the photo and command.
const CHOICES: [(Choice, &str, Color32, &str, &str); 3] = [
    (Choice::Bin, "\u{2716} Bin", crate::theme::DANGER, "BIN", "sort.bin"),
    (Choice::Favourite, "\u{2665} Favourite", FAVOURITE, "FAVOURITE", "sort.favourite"),
    (Choice::Keep, "\u{2714} Keep", KEEP, "KEEP", "sort.keep"),
];

const BACK: (&str, &str) = ("\u{27f2} Back", "sort.back");

/// The button that starts sorting, above the grid, and what it does.
pub(super) const START: (&str, &str) = (
    "\u{1f446} Sort through",
    "One photo at a time: keep (\u{27a1}), bin (\u{2b05}) or make a favourite (\u{2b06}), or drag it that \
        way, moving on after each. Goes through the chosen photos, or all shown, that are \
        neither picked nor rejected yet.",
);

/// The bar over the photo: the three choices, going back, stopping, and
/// how far through it is with what binning frees so far.
pub(super) fn bar(library: &Library, sorting: &Sorting, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ui.horizontal(|ui| {
        for (choice, label, colour, _, id) in CHOICES {
            let button = egui::Button::new(RichText::new(label).color(colour).strong());
            if ui.add(button).on_hover_text(keys::key_of(ui, id)).clicked() {
                picked.push(Sort::Choose(choice).into());
            }
        }
        let back = ui.add_enabled(sorting.done() > 0, egui::Button::new(BACK.0));
        if back.on_hover_text(keys::key_of(ui, BACK.1)).clicked() {
            picked.push(Sort::Back.into());
        }
        if ui.button("Done").on_hover_text(keys::key_of(ui, "sort.stop")).clicked() {
            picked.push(Sort::Stop.into());
        }
        progress(library, sorting, ui);
    });
    picked
}

fn progress(library: &Library, sorting: &Sorting, ui: &mut egui::Ui) {
    let (done, total) = (sorting.done(), sorting.photos.len());
    let fraction =
        if total == 0 { 1.0 } else { f32::nearest_from(done) / f32::nearest_from(total) };
    ui.add(ProgressBar::new(fraction).desired_width(120.0));
    let at = format!("Photo {} of {}", text::count(done + 1), text::count(total));
    let said = muted(format!("{at}   {}", tally(library, sorting)));
    ui.add(egui::Label::new(said).truncate());
}

/// "3 kept", "1 favourite" and "2 binned, freeing 12 MB", joined by middle dots.
fn tally(library: &Library, sorting: &Sorting) -> String {
    let favourites = sorting.count(Choice::Favourite);
    let favourites = if favourites == 1 { "favourite" } else { "favourites" };
    let mut said = format!(
        "{} kept \u{b7} {} {favourites} \u{b7} {} binned",
        text::count(sorting.count(Choice::Keep)),
        text::count(sorting.count(Choice::Favourite)),
        text::count(sorting.count(Choice::Bin)),
    );
    let frees = library.sorting_frees();
    if frees > 0 {
        said = format!("{said}, freeing {}", text::human_bytes(frees));
    }
    said
}

/// While sorting, a photo dragged far enough left is binned, right kept
/// and up made a favourite; let go sooner, it springs back. The word for
/// what letting go would do shows over the photo as it is dragged.
pub(super) fn swipe(
    view: &Viewer,
    pane: Rect,
    response: &egui::Response,
    ui: &egui::Ui,
) -> Option<Msg> {
    if view.zoom != Zoom::Fit {
        return None;
    }
    let leaning = leaning(view.pan, pane.size());
    if let Some((choice, far)) = leaning {
        sign(choice, far, pane, ui);
    }
    if !response.drag_stopped() {
        return None;
    }
    Some(match leaning.filter(|&(_, far)| far >= 1.0) {
        Some((choice, _)) => Sort::Choose(choice).into(),
        None => viewer::Msg::Zoom(Zoom::Fit).into(),
    })
}

/// The choice a photo dragged this far leans to, and how far, where one
/// is far enough to decide.
fn leaning((x, y): (f32, f32), size: Vec2) -> Option<(Choice, f32)> {
    let (across, up) = (x / (size.x * SWIPE), -y / (size.y * SWIPE));
    if across.abs() >= up {
        let choice = if across > 0.0 { Choice::Keep } else { Choice::Bin };
        (across.abs() > 0.05).then_some((choice, across.abs()))
    } else {
        (up > 0.05).then_some((Choice::Favourite, up))
    }
}

/// The word for a choice over the photo, plainer the less far it leans.
fn sign(choice: Choice, far: f32, pane: Rect, ui: &egui::Ui) {
    let Some((_, _, colour, word, _)) = CHOICES.into_iter().find(|c| c.0 == choice) else { return };
    let colour = colour.gamma_multiply(far.min(1.0));
    let at = pane.center_top() + Vec2::new(0.0, 48.0);
    ui.painter().text(at, Align2::CENTER_CENTER, word, FontId::proportional(40.0), colour);
}

/// What was sorted, once the photos run out or sorting stops: the counts,
/// the space binning frees, and moving the binned photos to the trash,
/// which asks first.
pub(super) fn summary(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(sorting) = library.sorting.as_ref().filter(|_| library.viewer.is_none()) else {
        return Vec::new();
    };
    let shown =
        Modal::new(Id::unique("sorting-summary")).show(ui.ctx(), |ui| told(library, sorting, ui));
    let close = shown.should_close();
    let mut picked = shown.inner;
    if close {
        picked.push(Sort::Close.into());
    }
    picked
}

/// The summary's words and buttons.
fn told(library: &Library, sorting: &Sorting, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(440.0);
    ui.label(RichText::new(heading(sorting)).strong().size(16.0));
    ui.label(tally(library, sorting));
    let binned = library.sorting_binned();
    if binned > 0 {
        ui.label(muted("Nothing has left the disk yet: binned photos are only rejected."));
    }
    let left = sorting.photos.len() - sorting.done();
    if left > 0 {
        ui.label(muted("Sorting through again later starts with the photos left."));
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| buttons(binned, left, ui)).inner
}

fn heading(sorting: &Sorting) -> String {
    match (sorting.done(), sorting.photos.len()) {
        (1, 1) => "Sorted the photo".to_owned(),
        (done, total) if done == total => format!("Sorted all {}", text::photos(total)),
        (done, total) => format!("Sorted {} of {}", text::count(done), text::photos(total)),
    }
}

fn buttons(binned: usize, left: usize, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    let trash = format!("Move {} to the trash\u{2026}", text::photos(binned));
    if binned > 0 && ui.button(trash).clicked() {
        picked.push(Sort::Trash.into());
    }
    if binned > 0 && ui.button("Show the rejected").clicked() {
        picked.push(Sort::ShowBinned.into());
    }
    if left > 0 && ui.button("Go on").clicked() {
        picked.push(Sort::Resume.into());
    }
    if ui.button("Done").clicked() {
        picked.push(Sort::Close.into());
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_leans_to_the_way_it_goes_furthest() {
        let size = Vec2::new(1000.0, 500.0);
        assert_eq!(leaning((0.0, 0.0), size), None);
        assert_eq!(leaning((200.0, 10.0), size), Some((Choice::Keep, 1.0)));
        assert_eq!(leaning((-100.0, 0.0), size), Some((Choice::Bin, 0.5)));
        assert_eq!(leaning((10.0, -100.0), size), Some((Choice::Favourite, 1.0)));
        assert_eq!(leaning((0.0, 100.0), size), None, "down is not a choice");
    }

    #[test]
    fn every_sign_and_hint_can_be_drawn_in_the_fonts_at_hand() {
        let ctx = egui::Context::default();
        let font = FontId::proportional(14.0);
        let mut said: Vec<&str> = CHOICES.iter().flat_map(|c| [c.1, c.3, c.4]).collect();
        said.extend([BACK.0, BACK.1, START.0, START.1, "Move 2 photos to the trash\u{2026}"]);
        for words in said {
            assert!(ctx.fonts_mut(|fonts| fonts.has_glyphs(&font, words)), "{words}");
        }
    }
}
