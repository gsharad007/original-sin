//! The map: where the shown photos were taken, and placing photos by hand.

use sin_catalog::map::MapView;
use sin_core::Place;

use super::{App, Cmd, Collection, Edit, Tab, library};

pub(crate) const WORLD: MapView = MapView { latitude: 20.0, longitude: 0.0, zoom: 2.0 };

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub view: MapView,
    pub server: String,
    pub fitted: bool,
}

impl Default for Map {
    fn default() -> Self {
        Self { view: WORLD, server: String::new(), fitted: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Pan(f64, f64),
    Zoom { steps: f64, anchor: (f64, f64), size: (f64, f64) },
    Fit((f64, f64)),
    Show(Vec<usize>),
    PlaceChosen(f64, f64),
    Server(String),
}

/// What a map message asks of the rest of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    None,
    Fit((f64, f64)),
    Show(Vec<usize>),
    Place(Place),
}

impl Map {
    pub fn on(&mut self, msg: Msg) -> Effect {
        match msg {
            Msg::Pan(dx, dy) => self.view = self.view.panned(dx, dy),
            Msg::Zoom { steps, anchor, size } => self.view = self.view.zoomed(steps, anchor, size),
            Msg::Fit(size) => return Effect::Fit(size),
            Msg::Show(members) => return Effect::Show(members),
            Msg::PlaceChosen(latitude, longitude) => {
                return Place::try_new(latitude, longitude, None)
                    .map_or(Effect::None, Effect::Place);
            }
            Msg::Server(server) => self.server = server,
        }
        Effect::None
    }

    pub fn fit(&mut self, places: &[Place], size: (f64, f64)) {
        self.view = if places.is_empty() { WORLD } else { MapView::fit(places, size) };
        self.fitted = true;
    }
}

impl App {
    pub(super) fn map_step(&mut self, msg: Msg) -> Vec<Cmd> {
        match self.map.on(msg) {
            Effect::None => Vec::new(),
            Effect::Fit(size) => {
                let places = self.shown_places();
                self.map.fit(&places, size);
                Vec::new()
            }
            Effect::Show(members) => self.show_on_map_click(&members),
            Effect::Place(place) => {
                self.tell_library(library::edit::Msg::Apply(Edit::Place(Some(place))))
            }
        }
    }

    fn shown_places(&self) -> Vec<Place> {
        let entries = self.library.shown.iter().filter_map(|&at| self.library.catalog.get(at));
        entries.filter_map(sin_catalog::Entry::place).collect()
    }

    fn show_on_map_click(&mut self, members: &[usize]) -> Vec<Cmd> {
        let entries = members.iter().filter_map(|&at| self.library.catalog.get(at));
        let paths = entries.map(|entry| entry.path().to_path_buf()).collect();
        self.tab = Tab::Library;
        drop(self.library.on(library::browse::Msg::Show(Collection::Paths(paths)).into()));
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panning_and_zooming_move_the_view() {
        let mut map = Map::default();
        assert_eq!(map.on(Msg::Pan(100.0, 0.0)), Effect::None);
        assert!((map.view.longitude - WORLD.longitude).abs() > 1.0);
        let size = (800.0, 600.0);
        drop(map.on(Msg::Zoom { steps: 1.0, anchor: (400.0, 300.0), size }));
        assert!(map.view.zoom > WORLD.zoom);
        drop(map.on(Msg::Server("https://t/{z}/{x}/{y}".into())));
        assert!(map.server.starts_with("https://t/"));
    }

    #[test]
    fn requests_for_the_library_become_effects() {
        let mut map = Map::default();
        assert_eq!(map.on(Msg::Fit((1.0, 1.0))), Effect::Fit((1.0, 1.0)));
        assert_eq!(map.on(Msg::Show(vec![3])), Effect::Show(vec![3]));
        assert!(matches!(map.on(Msg::PlaceChosen(10.0, 20.0)), Effect::Place(_)));
        assert_eq!(map.on(Msg::PlaceChosen(100.0, 20.0)), Effect::None);
    }

    #[test]
    fn fitting_nothing_shows_the_world() {
        let mut map = Map::default();
        map.fit(&[], (800.0, 600.0));
        assert_eq!((map.view, map.fitted), (WORLD, true));
        map.fit(&[Place::try_new(48.0, 2.0, None).expect("place")], (800.0, 600.0));
        assert!(map.view.zoom > WORLD.zoom);
    }
}
