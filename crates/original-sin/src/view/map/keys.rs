//! What the map answers of the keys: moving it, zooming, fitting all
//! photos in, and showing those nearest the middle.

use eframe::egui::{Rect, Ui};
use sin_catalog::map::Cluster;

use super::markers::Marker;
use crate::app::{Msg, map};
use crate::view::keys::here;

/// How far a key moves the map, in points.
const FAR: f64 = 80.0;
const PANS: [(&str, (f64, f64)); 4] = [
    ("map.left", (FAR, 0.0)),
    ("map.right", (-FAR, 0.0)),
    ("map.up", (0.0, FAR)),
    ("map.down", (0.0, -FAR)),
];
const ZOOMS: [(&str, f64); 2] = [("map.nearer", 1.0), ("map.further", -1.0)];

pub(super) fn pressed(ui: &Ui, area: Rect, groups: &[Marker<'_>]) -> Vec<Msg> {
    let near = here(ui, "map.show").then(|| nearest(area, groups)).flatten();
    let near = near.map(|group| map::Msg::Show(group.members.clone()));
    moves(ui, area).into_iter().chain(near).map(Msg::from).collect()
}

fn moves(ui: &Ui, area: Rect) -> Vec<map::Msg> {
    let size = (f64::from(area.width()), f64::from(area.height()));
    let anchor = (size.0 / 2.0, size.1 / 2.0);
    let pans = PANS.into_iter().filter(|(id, _)| here(ui, id));
    let pans = pans.map(|(_, (across, along))| map::Msg::Pan(across, along));
    let zooms = ZOOMS.into_iter().filter(|(id, _)| here(ui, id));
    let zooms = zooms.map(|(_, steps)| map::Msg::Zoom { steps, anchor, size });
    pans.chain(zooms).chain(here(ui, "map.fit").then_some(map::Msg::Fit(size))).collect()
}

fn nearest<'a>(area: Rect, groups: &[Marker<'a>]) -> Option<&'a Cluster> {
    let far = |(centre, _): &&Marker<'_>| centre.distance(area.center());
    groups.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map(|(_, group)| *group)
}
