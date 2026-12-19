//! Web Mercator maths for the map: tiles to fetch, where photos sit, clusters.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use sin_cast::{NearestFrom, SaturatingFrom};
use sin_core::Place;

/// The side of a map tile, in pixels.
pub const TILE_SIZE: f64 = 256.0;
/// The farthest out the map zooms.
pub const MIN_ZOOM: f64 = 1.0;
/// The farthest in the map zooms.
pub const MAX_ZOOM: f64 = 18.0;
const MAX_LATITUDE: f64 = 85.051_128_78;

/// What the map shows: its centre and how far it is zoomed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapView {
    /// The centre's latitude, in degrees.
    pub latitude: f64,
    /// The centre's longitude, in degrees.
    pub longitude: f64,
    /// The zoom: each step in shows twice as much detail.
    pub zoom: f64,
}

/// One map tile, as tile servers number them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TileKey {
    /// Its zoom level.
    pub z: u8,
    /// Its column, from the west.
    pub x: u32,
    /// Its row, from the north.
    pub y: u32,
}

/// A tile and where to draw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileSpot {
    /// The tile.
    pub key: TileKey,
    /// Its left edge on screen, in pixels.
    pub left: f64,
    /// Its top edge on screen, in pixels.
    pub top: f64,
    /// Its side on screen, in pixels.
    pub size: f64,
}

/// One marker for photos that would overlap on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// The marker's place across the screen: the photos' mean, in pixels.
    pub x: f64,
    /// The marker's place down the screen: the photos' mean, in pixels.
    pub y: f64,
    /// The photos it stands for, by the ids given.
    pub members: Vec<usize>,
}

impl Default for MapView {
    fn default() -> Self {
        Self { latitude: 20.0, longitude: 0.0, zoom: 2.0 }
    }
}

fn world_size(zoom: f64) -> f64 {
    TILE_SIZE * zoom.exp2()
}

/// Pixel position of a coordinate on the whole world map at `zoom`.
#[must_use]
pub fn project(latitude: f64, longitude: f64, zoom: f64) -> (f64, f64) {
    let size = world_size(zoom);
    let lat = latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    let x = (longitude + 180.0) / 360.0 * size;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0 * size;
    (x, y)
}

/// The latitude and longitude of a pixel position on the whole world map at
/// `zoom`.
#[must_use]
pub fn unproject(x: f64, y: f64, zoom: f64) -> (f64, f64) {
    let size = world_size(zoom);
    let longitude = (x / size).mul_add(360.0, -180.0);
    let n = (-2.0 * PI * y).mul_add(1.0 / size, PI);
    let latitude = n.sinh().atan().to_degrees();
    (latitude, wrap(longitude))
}

fn wrap(longitude: f64) -> f64 {
    (longitude + 180.0).rem_euclid(360.0) - 180.0
}

impl MapView {
    fn centre(&self) -> (f64, f64) {
        project(self.latitude, self.longitude, self.zoom)
    }

    /// Where `place` sits on a screen of `size` pixels.
    #[must_use]
    pub fn to_screen(&self, place: Place, size: (f64, f64)) -> (f64, f64) {
        let (cx, cy) = self.centre();
        let (x, y) = project(place.latitude(), place.longitude(), self.zoom);
        (x - cx + size.0 / 2.0, y - cy + size.1 / 2.0)
    }

    /// The latitude and longitude under a point of a screen of `size` pixels.
    #[must_use]
    pub fn from_screen(&self, point: (f64, f64), size: (f64, f64)) -> (f64, f64) {
        let (cx, cy) = self.centre();
        unproject(cx + point.0 - size.0 / 2.0, cy + point.1 - size.1 / 2.0, self.zoom)
    }

    /// The view moved by this many pixels across and down, as a drag moves
    /// it.
    #[must_use]
    pub fn panned(self, dx: f64, dy: f64) -> Self {
        let (cx, cy) = self.centre();
        let (latitude, longitude) = unproject(cx - dx, cy - dy, self.zoom);
        Self { latitude: latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE), longitude, ..self }
    }

    /// Zooms by `steps` while keeping the point under `anchor` where it is.
    #[must_use]
    pub fn zoomed(self, steps: f64, anchor: (f64, f64), size: (f64, f64)) -> Self {
        let fixed = self.from_screen(anchor, size);
        let zoom = (self.zoom + steps).clamp(MIN_ZOOM, MAX_ZOOM);
        let moved = Self { zoom, ..self };
        let Some(place) = Place::try_new(fixed.0, fixed.1, None) else { return moved };
        let (x, y) = moved.to_screen(place, size);
        moved.panned(anchor.0 - x, anchor.1 - y)
    }

    /// Frames every place with some room around it.
    #[must_use]
    pub fn fit(places: &[Place], size: (f64, f64)) -> Self {
        let Some(first) = places.first() else { return Self::default() };
        let bounds = places.iter().fold(
            (first.latitude(), first.longitude(), first.latitude(), first.longitude()),
            |(s, w, n, e), p| {
                (
                    s.min(p.latitude()),
                    w.min(p.longitude()),
                    n.max(p.latitude()),
                    e.max(p.longitude()),
                )
            },
        );
        let (s, w, n, e) = bounds;
        let (x0, y0) = project(n, w, 0.0);
        let (x1, y1) = project(s, e, 0.0);
        let span = ((x1 - x0) / (size.0 * 0.8)).max((y1 - y0) / (size.1 * 0.8)).max(f64::EPSILON);
        let zoom = (-span.log2()).clamp(MIN_ZOOM, 15.0);
        let (latitude, longitude) = unproject(f64::midpoint(x0, x1), f64::midpoint(y0, y1), 0.0);
        Self { latitude, longitude, zoom }
    }

    fn tile_zoom(&self) -> u8 {
        u8::saturating_from(self.zoom.round().clamp(MIN_ZOOM, MAX_ZOOM))
    }

    /// The tiles covering a viewport of `size`, with where to draw each.
    #[must_use]
    pub fn tiles(&self, size: (f64, f64)) -> Vec<TileSpot> {
        let z = self.tile_zoom();
        let tile = TILE_SIZE * (self.zoom - f64::from(z)).exp2();
        let (cx, cy) = self.centre();
        let corner = (cx - size.0 / 2.0, cy - size.1 / 2.0);
        let count = 1_u32 << z;
        let rows = u32::saturating_from((corner.1 / tile).floor().max(0.0))
            ..=u32::saturating_from(((corner.1 + size.1) / tile).floor().min(f64::from(count - 1)));
        let columns = i32::saturating_from((corner.0 / tile).floor())
            ..=i32::saturating_from(((corner.0 + size.0) / tile).floor());
        let place = move |(tx, ty): (i32, u32)| TileSpot {
            key: TileKey {
                z,
                x: u32::saturating_from(i64::from(tx).rem_euclid(i64::from(count))),
                y: ty,
            },
            left: f64::from(tx).mul_add(tile, -corner.0),
            top: f64::from(ty).mul_add(tile, -corner.1),
            size: tile,
        };
        rows.flat_map(|ty| columns.clone().map(move |tx| (tx, ty))).map(place).collect()
    }
}

/// Groups photos that would overlap on screen into one marker.
pub fn clusters(
    points: &[(usize, Place)],
    view: &MapView,
    size: (f64, f64),
    cell: f64,
) -> Vec<Cluster> {
    let mut cells: BTreeMap<(i64, i64), Cluster> = BTreeMap::new();
    for &(id, place) in points {
        let (x, y) = view.to_screen(place, size);
        if x < -cell || y < -cell || x > size.0 + cell || y > size.1 + cell {
            continue;
        }
        let key =
            (i64::saturating_from((x / cell).floor()), i64::saturating_from((y / cell).floor()));
        let found = cells.entry(key).or_insert_with(|| Cluster { x: 0.0, y: 0.0, members: vec![] });
        found.x += x;
        found.y += y;
        found.members.push(id);
    }
    cells.into_values().map(centred).collect()
}

fn centred(mut cluster: Cluster) -> Cluster {
    let count = f64::nearest_from(cluster.members.len());
    cluster.x /= count;
    cluster.y /= count;
    cluster
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (800.0, 600.0);

    fn place(lat: f64, lon: f64) -> Place {
        Place::try_new(lat, lon, None).expect("place")
    }

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn projection_round_trips() {
        for (lat, lon) in [(0.0, 0.0), (51.5, -0.12), (-33.9, 151.2), (85.0, 179.9)] {
            let (x, y) = project(lat, lon, 5.0);
            assert!(near(unproject(x, y, 5.0), (lat, lon)), "{lat},{lon}");
        }
        assert!(near(project(0.0, 0.0, 0.0), (128.0, 128.0)));
    }

    #[test]
    fn the_centre_of_the_view_is_the_centre_of_the_screen() {
        let view = MapView { latitude: 48.85, longitude: 2.35, zoom: 12.0 };
        assert!(near(view.to_screen(place(48.85, 2.35), SIZE), (400.0, 300.0)));
        assert!(near(view.from_screen((400.0, 300.0), SIZE), (48.85, 2.35)));
    }

    #[test]
    fn panning_moves_the_world_with_the_pointer() {
        let view = MapView { latitude: 10.0, longitude: 10.0, zoom: 6.0 };
        let target = place(10.0, 10.0);
        let moved = view.panned(30.0, -20.0);
        assert!(near(moved.to_screen(target, SIZE), (430.0, 280.0)));
    }

    #[test]
    fn zooming_keeps_the_anchor_still() {
        let view = MapView { latitude: 40.0, longitude: -3.7, zoom: 5.0 };
        let anchor = (100.0, 450.0);
        let under = view.from_screen(anchor, SIZE);
        let zoomed = view.zoomed(1.5, anchor, SIZE);
        assert!((zoomed.zoom - 6.5).abs() < 1e-9);
        let after = zoomed.from_screen(anchor, SIZE);
        assert!((after.0 - under.0).abs() < 1e-4 && (after.1 - under.1).abs() < 1e-4);
        assert!((view.zoomed(100.0, anchor, SIZE).zoom - MAX_ZOOM).abs() < 1e-9);
    }

    #[test]
    fn tiles_cover_the_whole_viewport() {
        let view = MapView { latitude: 0.0, longitude: 0.0, zoom: 3.0 };
        let tiles = view.tiles(SIZE);
        assert!(tiles.iter().all(|t| t.key.z == 3 && t.key.x < 8 && t.key.y < 8));
        let covers = |x: f64, y: f64| {
            tiles
                .iter()
                .any(|t| t.left <= x && x < t.left + t.size && t.top <= y && y < t.top + t.size)
        };
        assert!(covers(0.0, 0.0) && covers(799.0, 599.0) && covers(400.0, 300.0));
        let half = MapView { zoom: 3.4, ..view }.tiles(SIZE);
        assert!(half.iter().all(|t| t.key.z == 3 && t.size > TILE_SIZE));
    }

    #[test]
    fn fitting_frames_every_place() {
        let places = [place(48.85, 2.35), place(41.9, 12.5), place(52.5, 13.4)];
        let view = MapView::fit(&places, SIZE);
        for p in places {
            let (x, y) = view.to_screen(p, SIZE);
            assert!((0.0..=SIZE.0).contains(&x) && (0.0..=SIZE.1).contains(&y));
        }
        assert_eq!(MapView::fit(&[], SIZE), MapView::default());
        assert!(MapView::fit(&[place(1.0, 1.0)], SIZE).zoom <= 15.0);
    }

    #[test]
    fn close_photos_share_a_marker_and_offscreen_ones_have_none() {
        let view = MapView { latitude: 48.85, longitude: 2.35, zoom: 10.0 };
        let points =
            [(1, place(48.85, 2.35)), (2, place(48.8501, 2.3501)), (3, place(-40.0, 100.0))];
        let found = clusters(&points, &view, SIZE, 40.0);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].members, [1, 2]);
        assert!((found[0].x - 400.0).abs() < 2.0);
    }
}
