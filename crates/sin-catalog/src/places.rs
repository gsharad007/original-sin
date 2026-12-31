//! Offline place names: the nearest town to a coordinate, from `GeoNames` data.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use sin_core::Place;

use crate::entry::PlaceName;
use crate::held::Held;
use sin_cast::SaturatingFrom;

const EARTH_RADIUS_KM: f64 = 6371.0;
const MAX_DISTANCE_KM: f64 = 40.0;

/// A town, as `GeoNames` lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Town {
    /// Its name.
    pub name: String,
    /// Its country's name.
    pub country: String,
    /// Its latitude, in degrees.
    pub latitude: f64,
    /// Its longitude, in degrees.
    pub longitude: f64,
}

/// A town whose name every photo taken in it shares.
#[derive(Clone, Debug)]
struct Spot {
    name: Held<PlaceName>,
    latitude: f64,
    longitude: f64,
}

impl From<Town> for Spot {
    fn from(town: Town) -> Self {
        let Town { name: city, country, latitude, longitude } = town;
        Self { name: PlaceName { city, country }.into(), latitude, longitude }
    }
}

/// A grid of one-degree cells, so a lookup only measures nearby towns.
#[derive(Clone, Debug, Default)]
pub struct Gazetteer {
    towns: Vec<Spot>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

fn cell_of(latitude: f64, longitude: f64) -> (i32, i32) {
    (i32::saturating_from(latitude.floor()), i32::saturating_from(longitude.floor()))
}

/// A cell and the eight that touch it.
fn around((row, column): (i32, i32)) -> impl Iterator<Item = (i32, i32)> {
    (row - 1..=row + 1).flat_map(move |row| (column - 1..=column + 1).map(move |at| (row, at)))
}

/// The distance between two points, latitude and longitude in degrees, along
/// the earth's surface in kilometres.
#[must_use]
pub fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lat2) = (a.0.to_radians(), b.0.to_radians());
    let dlat = lat2 - lat1;
    let dlon = (b.1 - a.1).to_radians();
    let h =
        (lat1.cos() * lat2.cos()).mul_add((dlon / 2.0).sin().powi(2), (dlat / 2.0).sin().powi(2));
    2.0 * EARTH_RADIUS_KM * h.sqrt().min(1.0).asin()
}

impl Gazetteer {
    /// A gazetteer of these towns.
    #[must_use]
    pub fn new(towns: Vec<Town>) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (at, town) in towns.iter().enumerate() {
            cells.entry(cell_of(town.latitude, town.longitude)).or_default().push(at);
        }
        Self { towns: towns.into_iter().map(Spot::from).collect(), cells }
    }

    /// How many towns it holds.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.towns.len()
    }

    /// Whether it holds no towns.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.towns.is_empty()
    }

    /// The town nearest `place`, if one is within a degree's cell of it, with
    /// its distance in kilometres.
    fn nearest(&self, place: Place) -> Option<(&Spot, f64)> {
        let here = (place.latitude(), place.longitude());
        let found =
            around(cell_of(here.0, here.1)).filter_map(|cell| self.cells.get(&cell)).flatten();
        found
            .filter_map(|&at| self.towns.get(at))
            .map(|town| (town, distance_km(here, (town.latitude, town.longitude))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The town and country of `place`: the nearest town, if within 40 km.
    #[must_use]
    pub fn name_of(&self, place: Place) -> Option<Held<PlaceName>> {
        let (town, distance) = self.nearest(place)?;
        (distance <= MAX_DISTANCE_KM).then(|| town.name.clone())
    }

    /// Compact text form for the cache: one town per line, tab separated.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.towns
            .iter()
            .try_fold(String::new(), |mut out, t| {
                let PlaceName { city, country } = &*t.name;
                writeln!(out, "{city}\t{country}\t{:.5}\t{:.5}", t.latitude, t.longitude)
                    .map(|()| out)
            })
            .unwrap_or_default()
    }

    /// The gazetteer `to_text` wrote; lines that are not a town are skipped.
    pub fn from_text(text: &str) -> Self {
        Self::new(text.lines().filter_map(town_from_line).collect())
    }
}

fn town_from_line(line: &str) -> Option<Town> {
    let mut parts = line.split('\t');
    let name = parts.next()?.to_owned();
    let country = parts.next()?.to_owned();
    let latitude = parts.next()?.parse().ok()?;
    let longitude = parts.next()?.parse().ok()?;
    Some(Town { name, country, latitude, longitude })
}

/// Country code to English name, from `GeoNames` `countryInfo.txt`.
#[must_use]
pub fn parse_countries(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let columns: Vec<&str> = line.split('\t').collect();
            Some((columns.first()?.to_string(), columns.get(4)?.to_string()))
        })
        .filter(|(code, name)| !code.is_empty() && !name.is_empty())
        .collect()
}

/// Towns from a `GeoNames` `citiesNNNN.txt` dump, with country names filled in.
#[must_use]
pub fn parse_towns(text: &str, countries: &BTreeMap<String, String>) -> Vec<Town> {
    text.lines()
        .filter_map(|line| {
            let columns: Vec<&str> = line.split('\t').collect();
            let code = columns.get(8)?;
            Some(Town {
                name: columns.get(1)?.to_string(),
                country: countries.get(*code).cloned().unwrap_or_else(|| (*code).to_owned()),
                latitude: columns.get(4)?.parse().ok()?,
                longitude: columns.get(5)?.parse().ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gazetteer() -> Gazetteer {
        let countries = parse_countries(
            "#ISO\tx\tx\tx\tCountry\nFR\tFRA\t250\tFR\tFrance\nIT\tITA\t380\tIT\tItaly\n\n",
        );
        let line = |name: &str, lat: f64, lon: f64, code: &str| {
            format!("1\t{name}\t{name}\t\t{lat}\t{lon}\tP\tPPL\t{code}\t\t\t\t\t\t1000\n")
        };
        let dump = [
            line("Paris", 48.85341, 2.3488, "FR"),
            line("Versailles", 48.80359, 2.13424, "FR"),
            line("Roma", 41.89193, 12.51133, "IT"),
            line("Nowhere", 0.0, 0.0, "ZZ"),
        ]
        .concat();
        Gazetteer::new(parse_towns(&format!("{dump}broken line\n"), &countries))
    }

    #[test]
    fn the_nearest_town_names_a_place() {
        let gazetteer = gazetteer();
        assert_eq!(gazetteer.len(), 4);
        let near_paris = Place::try_new(48.86, 2.35, None).expect("place");
        let name = gazetteer.name_of(near_paris).expect("name");
        assert_eq!(name.label(), "Paris, France");
        let near_versailles = Place::try_new(48.80, 2.12, None).expect("place");
        assert_eq!(
            gazetteer.name_of(near_versailles).map(|n| n.city.clone()),
            Some("Versailles".into())
        );
    }

    #[test]
    fn a_town_just_over_the_edge_of_a_cell_is_found_from_every_side() {
        let line = "1\tEdge\tEdge\t\t10.5\t20.5\tP\tPPL\tFR\t\t\t\t\t\t1000\n";
        let gazetteer = Gazetteer::new(parse_towns(line, &parse_countries("")));
        let is_found = |latitude: f64, longitude: f64| {
            let place = Place::try_new(latitude, longitude, None).expect("place");
            gazetteer.nearest(place).is_some()
        };
        let around = [(9.9, 19.9), (9.9, 21.1), (11.1, 19.9), (11.1, 21.1), (10.1, 20.1)];
        assert!(around.into_iter().all(|(latitude, longitude)| is_found(latitude, longitude)));
        let far = [(8.9, 20.5), (12.1, 20.5), (10.5, 18.9), (10.5, 22.1)];
        assert!(!far.into_iter().any(|(latitude, longitude)| is_found(latitude, longitude)));
    }

    #[test]
    fn a_place_far_from_every_town_has_no_name() {
        let gazetteer = gazetteer();
        let atlantic = Place::try_new(45.0, -30.0, None).expect("place");
        assert_eq!(gazetteer.name_of(atlantic), None);
        let empty_quarter = Place::try_new(48.5, 3.0, None).expect("place");
        assert_eq!(gazetteer.name_of(empty_quarter), None);
        assert!(Gazetteer::default().is_empty());
    }

    #[test]
    fn the_cache_text_round_trips() {
        let gazetteer = gazetteer();
        let back = Gazetteer::from_text(&gazetteer.to_text());
        assert_eq!(back.len(), gazetteer.len());
        let rome = Place::try_new(41.9, 12.5, None).expect("place");
        assert_eq!(back.name_of(rome).map(|n| n.label()), Some("Roma, Italy".into()));
        assert_eq!(Gazetteer::from_text("bad\n").len(), 0);
    }

    #[test]
    fn distances_are_great_circle_kilometres() {
        let paris_to_rome = distance_km((48.8534, 2.3488), (41.8919, 12.5113));
        assert!((paris_to_rome - 1106.0).abs() < 5.0, "{paris_to_rome}");
        assert!(distance_km((0.0, 0.0), (0.0, 0.0)).abs() < 1e-9);
    }
}
