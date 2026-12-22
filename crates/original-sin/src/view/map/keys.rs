//! The map by keys: the arrows move it, plus and minus zoom, 0 fits all
//! photos in, and Enter shows the photos nearest the middle.

use eframe::egui::{self, Key, Modifiers, Rect};
use sin_catalog::map::Cluster;

use super::screen;
use crate::app::{Msg, map};

/// How far an arrow key moves the map, in points.
const FAR: f64 = 80.0;
const PANS: [(Key, (f64, f64)); 4] = [
    (Key::ArrowLeft, (FAR, 0.0)),
    (Key::ArrowRight, (-FAR, 0.0)),
    (Key::ArrowUp, (0.0, FAR)),
    (Key::ArrowDown, (0.0, -FAR)),
];
const ZOOMS: [(Key, f64); 3] = [(Key::Plus, 1.0), (Key::Equals, 1.0), (Key::Minus, -1.0)];

pub(super) fn pressed(ui: &egui::Ui, area: Rect, groups: &[Cluster]) -> Vec<Msg> {
    let over = ui.memory(|memory| memory.top_modal_layer().is_some());
    if over || ui.ctx().egui_wants_keyboard_input() {
        return Vec::new();
    }
    let near = down(ui, Key::Enter).then(|| nearest(area, groups)).flatten();
    let near = near.map(|group| map::Msg::Show(group.members.clone()));
    moves(ui, area).into_iter().chain(near).map(Msg::from).collect()
}

fn down(ui: &egui::Ui, key: Key) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::NONE, key))
}

fn moves(ui: &egui::Ui, area: Rect) -> Vec<map::Msg> {
    let size = (f64::from(area.width()), f64::from(area.height()));
    let anchor = (size.0 / 2.0, size.1 / 2.0);
    let pans = PANS.into_iter().filter(|(key, _)| down(ui, *key));
    let pans = pans.map(|(_, (across, along))| map::Msg::Pan(across, along));
    let zooms = ZOOMS.into_iter().filter(|(key, _)| down(ui, *key));
    let zooms = zooms.map(|(_, steps)| map::Msg::Zoom { steps, anchor, size });
    pans.chain(zooms).chain(down(ui, Key::Num0).then_some(map::Msg::Fit(size))).collect()
}

fn nearest(area: Rect, groups: &[Cluster]) -> Option<&Cluster> {
    let far = |group: &&Cluster| screen(area, group.x, group.y).distance(area.center());
    groups.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
}
