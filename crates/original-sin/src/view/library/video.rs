//! The controls over a video in the viewer: play and pause, a bar to seek
//! on with the part to keep marked on it, the time, the sound, and saving
//! the marked part as a trimmed copy. Space plays and pauses, I and O mark
//! the start and end of the part to keep, and M turns the sound off and on.

use eframe::egui::{self, Button, Color32, Pos2, Rect, RichText, Slider, Stroke, UiBuilder, Vec2};
use sin_video::trim::Cut;

use super::muted;
use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::tools::{self, Tool};
use crate::app::library::video::{End, Msg as Video};
use crate::gallery::{Gallery, Showing};
use crate::view::keys;
use sin_cast::NearestFrom;

/// Where the controls sit, at the foot of the picture.
const HEIGHT: f32 = 64.0;

pub(super) fn controls(
    library: &Library,
    gallery: &Gallery,
    pane: Rect,
    ui: &mut egui::Ui,
) -> Vec<Msg> {
    let in_view = library.video_in_view();
    let showing = gallery.video.as_ref().filter(|showing| Some(&showing.path) == in_view.as_ref());
    let Some(showing) = showing else { return start(pane, ui) };
    if let (Some(problem), None) = (&showing.problem, &showing.texture) {
        return cannot_play(problem, pane, ui);
    }
    let strip = Rect::from_min_max(
        Pos2::new(pane.left() + 12.0, pane.bottom() - HEIGHT - 8.0),
        Pos2::new(pane.right() - 12.0, pane.bottom() - 8.0),
    );
    ui.painter().rect_filled(strip, 8.0, Color32::from_black_alpha(170));
    let mut bar = ui.new_child(UiBuilder::new().max_rect(strip.shrink(6.0)));
    let mut picked = playing_row(library, showing, &mut bar);
    picked.extend(trimming_row(library, showing, &mut bar));
    picked.extend(by_keys(library, showing, ui));
    picked
}

/// Before playing: the picture of the video with a button to play it.
fn start(pane: Rect, ui: &mut egui::Ui) -> Vec<Msg> {
    let button = Button::new(RichText::new("\u{25b6} Play").size(22.0)).corner_radius(26.0);
    let at = Rect::from_center_size(pane.center(), Vec2::new(150.0, 52.0));
    let mut picked: Vec<Msg> = ui
        .put(at, button)
        .on_hover_text(keys::key_of(ui, "video.play"))
        .clicked()
        .then(|| Video::Play(0.0).into())
        .into_iter()
        .collect();
    let space = keys::here(ui, "video.play");
    picked.extend(space.then(|| Video::Play(0.0).into()));
    picked
}

/// Why the video cannot play here, and the system's own player instead.
fn cannot_play(problem: &str, pane: Rect, ui: &mut egui::Ui) -> Vec<Msg> {
    let at = Rect::from_center_size(pane.center(), Vec2::new(pane.width().min(420.0), 90.0));
    let mut inside = ui.new_child(UiBuilder::new().max_rect(at));
    inside
        .vertical_centered(|ui| {
            ui.label(muted(problem));
            ui.button("Open in your video player")
                .clicked()
                .then(|| tools::Msg::Run(Tool::OpenFile).into())
        })
        .inner
        .into_iter()
        .collect()
}

/// A button that a key presses too, as its hint says.
fn pressed(ui: &mut egui::Ui, button: Button<'_>, (hint, id): (&str, &str)) -> bool {
    let hint = keys::with_key(ui, hint, id);
    ui.add(button).on_hover_text(hint).clicked()
}

/// Play or pause, the bar, the time and the sound.
fn playing_row(library: &Library, showing: &Showing, ui: &mut egui::Ui) -> Vec<Msg> {
    let muted = library.video.muted;
    ui.horizontal(|ui| {
        let sign = Button::new(if showing.playing { "\u{23f8}" } else { "\u{25b6}" });
        let play = pressed(ui, sign, ("Play or pause", "video.play")).then(|| toggled(showing));
        let mute = Button::selectable(muted, "Mute");
        let mute = pressed(ui, mute, ("Sound off or on", "video.mute"));
        let mute = mute.then_some(Video::Mute(!muted));
        let time = format!("{} / {}", clock(showing.at, false), clock(showing.duration, false));
        ui.label(RichText::new(time).monospace().color(Color32::WHITE));
        let sought = seek_bar(library, showing, ui);
        play.into_iter().chain(mute).map(Msg::from).chain(sought).collect()
    })
    .inner
}

/// Pausing a video that plays, and playing one that does not.
const fn toggled(showing: &Showing) -> Video {
    if showing.playing { Video::Pause } else { Video::Play(showing.at) }
}

/// The bar to seek on, with the part to keep shaded. The video moves when
/// the knob is let go.
fn seek_bar(library: &Library, showing: &Showing, ui: &mut egui::Ui) -> Option<Msg> {
    let id = egui::Id::unique("video-seeking");
    let mut value = ui.data(|data| data.get_temp::<f64>(id)).unwrap_or(showing.at);
    ui.spacing_mut().slider_width = ui.available_width().max(60.0);
    let range = 0.0..=showing.duration.max(0.01);
    let slider = Slider::new(&mut value, range).show_value(false);
    let response = ui.add(slider).on_hover_text("Where in the video: drag to move");
    shade(library.marks(), showing.duration, response.rect, ui);
    if response.dragged() {
        ui.data_mut(|data| data.insert_temp(id, value));
        return None;
    }
    let sought = response.drag_stopped() || response.changed();
    ui.data_mut(|data| data.remove::<f64>(id));
    sought.then(|| Video::Seek(value).into())
}

/// The part to keep, over the bar.
fn shade(marks: (Option<f64>, Option<f64>), duration: f64, bar: Rect, ui: &egui::Ui) {
    if duration <= 0.0 || marks == (None, None) {
        return;
    }
    let x = |at: f64| {
        bar.width().mul_add(f32::nearest_from((at / duration).clamp(0.0, 1.0)), bar.left())
    };
    let (start, end) = (x(marks.0.unwrap_or(0.0)), x(marks.1.unwrap_or(duration)));
    let kept =
        Rect::from_x_y_ranges(start..=end.max(start), bar.center().y - 3.0..=bar.center().y + 3.0);
    let accent = crate::theme::ACCENT;
    ui.painter().rect_filled(kept, 2.0, accent.gamma_multiply(0.5));
    for edge in [start, end] {
        let line = [Pos2::new(edge, bar.top()), Pos2::new(edge, bar.bottom())];
        ui.painter().line_segment(line, Stroke::new(2.0, accent));
    }
}

const ENDS: [(End, &str, (&str, &str)); 2] = [
    (End::Start, "[ Start", ("The part to keep starts here", "video.start")),
    (End::End, "End ]", ("The part to keep ends here", "video.end")),
];

/// Marking the part to keep and saving it.
fn trimming_row(library: &Library, showing: &Showing, ui: &mut egui::Ui) -> Vec<Msg> {
    let marks = library.marks();
    ui.horizontal(|ui| {
        let ends = ENDS.into_iter();
        let marked = ends.filter(|(_, name, hint)| pressed(ui, Button::new(*name), *hint));
        let mut picked: Vec<Msg> =
            marked.map(|(end, ..)| Video::Mark(end, showing.at).into()).collect();
        if marks == (None, None) {
            ui.label(muted("Mark a part to keep it as a new video"));
        } else {
            picked.extend(saving(library, showing, marks, ui));
        }
        picked
    })
    .inner
}

/// The part marked, and how to save it.
fn saving(
    library: &Library,
    showing: &Showing,
    (from, to): (Option<f64>, Option<f64>),
    ui: &mut egui::Ui,
) -> Vec<Msg> {
    let (from, to) = (from.unwrap_or(0.0), to.unwrap_or(showing.duration));
    let part = format!("{} \u{2013} {}", clock(from, true), clock(to, true));
    ui.label(RichText::new(part).color(Color32::WHITE));
    let clear = ui.small_button("Clear").on_hover_text("Clear the marks").clicked();
    let mut picked: Vec<Msg> = clear.then(|| Video::Unmark.into()).into_iter().collect();
    picked.extend(cut(library.video.cut, ui));
    let save = ui
        .button("Save the part")
        .on_hover_text("A new video beside this one, which stays as it is");
    picked.extend(save.clicked().then(|| Video::Trim(showing.duration).into()));
    picked
}

/// Whether the cut is exact or quick.
fn cut(cut: Cut, ui: &mut egui::Ui) -> Option<Msg> {
    let mut exact = cut == Cut::Exact;
    let hint = "Cut exactly where marked, encoding the part again: slower. Otherwise the part is \
                copied as it is, losing nothing, from the nearest key picture before the start.";
    let changed = ui.checkbox(&mut exact, "Exact").on_hover_text(hint).changed();
    changed.then(|| Video::Cut(if exact { Cut::Exact } else { Cut::Quick }).into())
}

/// Playing, the part to keep and the sound, by keys.
fn by_keys(library: &Library, showing: &Showing, ui: &egui::Ui) -> Vec<Msg> {
    let answers = [
        ("video.play", toggled(showing)),
        ("video.start", Video::Mark(End::Start, showing.at)),
        ("video.end", Video::Mark(End::End, showing.at)),
        ("video.mute", Video::Mute(!library.video.muted)),
    ];
    keys::answered(ui, answers)
}

/// `1:05`, or `1:05.3` with tenths; hours when there are any.
fn clock(seconds: f64, tenths: bool) -> String {
    let tenth = crate::app::library::video::tenths(seconds);
    let whole = tenth / 10;
    let (hours, minutes, secs) = (whole / 3600, whole / 60 % 60, whole % 60);
    let tail = if tenths { format!(".{}", tenth % 10) } else { String::new() };
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}{tail}")
    } else {
        format!("{minutes}:{secs:02}{tail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_a_clock() {
        assert_eq!(clock(65.0, false), "1:05");
        assert_eq!(clock(65.34, true), "1:05.3");
        assert_eq!(clock(3_725.0, false), "1:02:05");
        assert_eq!(clock(-3.0, true), "0:00.0");
    }
}
