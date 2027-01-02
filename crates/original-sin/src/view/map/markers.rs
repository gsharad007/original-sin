//! The markers on the map: gathered once for each zoom level and kept until
//! other photos are shown, as going through a large library for each frame
//! would make moving the map judder.

use std::sync::Arc;

use eframe::egui::{Pos2, Rect, Ui};
use sin_catalog::map::{Cluster, MapView, Placed};

use super::screen;
use crate::app::App;

/// The side of the square of map one marker stands for, in points.
const CELL: f64 = 56.0;

/// A marker on the screen, and where.
pub(super) type Marker<'a> = (Pos2, &'a Cluster);

#[derive(Clone)]
pub(super) struct Markers {
    /// What was shown when the photos were gone through.
    arranged: u64,
    level: u8,
    placed: Arc<Placed>,
    clusters: Arc<Vec<Cluster>>,
}

/// The markers for the photos shown and how far the map is zoomed.
pub(super) fn now(app: &App, ui: &Ui) -> Markers {
    let id = ui.scope_id().with("map-markers");
    let markers = Markers::of(app, ui.data(|data| data.get_temp(id)));
    ui.data_mut(|data| data.insert_temp(id, markers.clone()));
    markers
}

impl Markers {
    /// The markers now, with what may stay of those `kept`.
    fn of(app: &App, kept: Option<Self>) -> Self {
        let (arranged, level) = (app.library.arranged, app.map.view.level());
        let kept = kept.filter(|kept| kept.arranged == arranged);
        let gone_through = || Arc::new(app.library.catalog.placed(&app.library.shown));
        match kept {
            Some(kept) if kept.level == level => kept,
            kept => {
                let placed = kept.map_or_else(gone_through, |kept| kept.placed);
                let clusters = Arc::new(placed.clusters(level, CELL));
                Self { arranged, level, placed, clusters }
            }
        }
    }

    /// How many of the photos shown have a place.
    pub(super) fn placed(&self) -> usize {
        self.placed.len()
    }

    /// The markers any part of which may be in this part of the window.
    pub(super) fn within(&self, view: MapView, area: Rect) -> Vec<Marker<'_>> {
        let size = (f64::from(area.width()), f64::from(area.height()));
        let around = area.expand(56.0);
        let spots = self.clusters.iter().map(|cluster| {
            let (x, y) = view.spot(cluster, size);
            (screen(area, x, y), cluster)
        });
        spots.filter(|(centre, _)| around.contains(*centre)).collect()
    }
}
