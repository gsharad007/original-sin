//! A slider of the edits, with what the pointer and the arrow keys do.

use std::ops::RangeInclusive;

use eframe::egui::{self, Key, Slider};
use sin_catalog::develop::Adjust;

use super::{adjust, send};
use crate::app::Msg;
use crate::app::library::retouch as edit;
use crate::view::reach;

/// What a slider shows: its value, range, step and where it rests.
pub(super) struct Dial<'a> {
    label: &'a str,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    rest: f64,
}

impl<'a> Dial<'a> {
    pub(super) const fn new(label: &'a str, value: f64, range: RangeInclusive<f64>) -> Self {
        let rest = 0.0_f64.clamp(*range.start(), *range.end());
        Self { label, value, range, step: 1.0, rest }
    }

    pub(super) const fn step(self, step: f64) -> Self {
        Self { step, ..self }
    }

    pub(super) const fn resting(self, rest: f64) -> Self {
        Self { rest, ..self }
    }

    fn slider(self, moved: &'a mut f64) -> Slider<'a> {
        let decimals = usize::from(self.step < 1.0);
        let slider = Slider::new(moved, self.range).step_by(self.step);
        slider.fixed_decimals(decimals).text(self.label).update_while_editing(false)
    }
}

/// A slider that previews while dragged and saves once let go. A double
/// click puts it back to rest.
pub(super) fn tuned(ui: &mut egui::Ui, dial: Dial<'_>, make: impl Fn(f64) -> Adjust) -> Vec<Msg> {
    let (last, rest, mut moved) = (dial.value, dial.rest, dial.value);
    let response = ui.add(dial.slider(&mut moved));
    if rail_double_clicked(&response, ui) {
        return vec![adjust(make(rest))];
    }
    let preview = response.changed().then(|| send(edit::Msg::Preview(make(moved))));
    let set = set(&response, ui).then_some(moved).or_else(|| slid(&response, ui).then_some(last));
    preview.into_iter().chain(set.map(|value| adjust(make(value)))).collect()
}

/// Whether the rail was double-clicked, which a slider itself only feels
/// drags on. The value beside it keeps clicks of its own.
fn rail_double_clicked(slider: &egui::Response, ui: &egui::Ui) -> bool {
    let size = egui::vec2(ui.spacing().slider_width, slider.rect.height());
    let rail = egui::Rect::from_min_size(slider.rect.min, size);
    ui.interact(rail, slider.id.with("rail"), egui::Sense::CLICK).double_clicked()
}

/// Whether a value was let go of or typed, rather than still being slid.
fn set(response: &egui::Response, ui: &egui::Ui) -> bool {
    let sliding = response.dragged() || (response.has_focus() && !reach::typing(ui.ctx()));
    response.drag_stopped() || (response.changed() && !sliding)
}

/// Whether the arrow keys that slid it were let go, or went elsewhere: all
/// they did is then one step to undo.
fn slid(response: &egui::Response, ui: &egui::Ui) -> bool {
    let id = response.id.with("sliding");
    let before = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or_default();
    let now = response.changed() && !response.dragged() && !reach::typing(ui.ctx());
    let sliding = now || (before && response.has_focus() && held(ui));
    ui.data_mut(|data| data.insert_temp(id, sliding));
    ask_again(ui, sliding);
    before && !sliding
}

/// Looks again at once, as a quick press may bring no frame of its own.
fn ask_again(ui: &egui::Ui, sliding: bool) {
    if sliding {
        ui.ctx().request_repaint();
    }
}

fn held(ui: &egui::Ui) -> bool {
    ui.input(|input| input.key_down(Key::ArrowLeft) || input.key_down(Key::ArrowRight))
}
