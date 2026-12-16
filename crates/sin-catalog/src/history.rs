//! Google's location history read as a track to place photos by: the
//! `Records.json` and monthly semantic files of a Takeout, and the
//! `Timeline.json` a phone exports from Google Maps, on Android or iPhone.

use std::fmt;
use std::io::BufRead;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sin_core::{Place, UtcSecond};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::gpx::{Stay, Track, TrackPoint};

/// Points said to be further than this from where the phone was, in
/// metres, are left out: a cell tower's guess places nothing well.
const ROUGHEST_METRES: f64 = 1_000.0;

/// Reads a location history file, of whichever of Google's kinds.
///
/// # Errors
///
/// When it cannot be read, or is not JSON of a kind Google writes.
pub fn parse(mut reader: impl BufRead) -> Result<Track, String> {
    let first = first_byte(&mut reader).map_err(|e| e.to_string())?;
    let mut found = Found::default();
    if first == Some(b'[') {
        let segments: Vec<Segment> = serde_json::from_reader(reader).map_err(|e| e.to_string())?;
        for segment in &segments {
            found.segment(segment);
        }
    } else {
        let export: Export = serde_json::from_reader(reader).map_err(|e| e.to_string())?;
        found.export(export);
    }
    Ok(Track::history(found.points, found.stays, found.zones, true))
}

/// The first byte that is not a byte-order mark or white space, if any.
fn first_byte(reader: &mut impl BufRead) -> std::io::Result<Option<u8>> {
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(None);
        }
        let skip = buffer.iter().take_while(|b| b.is_ascii_whitespace() || **b >= 0x80).count();
        if let Some(&byte) = buffer.get(skip) {
            reader.consume(skip);
            return Ok(Some(byte));
        }
        let all = buffer.len();
        reader.consume(all);
    }
}

#[derive(Default)]
struct Found {
    points: Vec<TrackPoint>,
    stays: Vec<Stay>,
    zones: Vec<(UtcSecond, i64)>,
}

impl Found {
    fn export(&mut self, export: Export) {
        let Fixes(fixes) = export.locations;
        for (at, place) in fixes {
            self.point(Some(at), Some(place));
        }
        export.timeline_objects.iter().for_each(|object| self.timeline_object(object));
        export.semantic_segments.iter().for_each(|segment| self.segment(segment));
        export.raw_signals.iter().filter_map(|s| s.position.as_ref()).for_each(|p| self.signal(p));
    }

    fn point(&mut self, at: Option<Moment>, place: Option<Place>) {
        let (Some(at), Some(place)) = (at, place) else { return };
        self.zones.extend(at.zone());
        self.points.push(TrackPoint { at: at.utc, place });
    }

    fn stay(&mut self, from: Option<Moment>, to: Option<Moment>, place: Option<Place>) {
        let (Some(from), Some(to), Some(place)) = (from, to, place) else { return };
        self.zones.extend(from.zone().into_iter().chain(to.zone()));
        self.stays.push(Stay { from: from.utc, to: to.utc, place });
    }

    fn timeline_object(&mut self, object: &TimelineObject) {
        if let Some(visit) = &object.place_visit {
            let (from, to) = visit.duration.as_ref().map_or((None, None), Duration::ends);
            let place = visit.location.as_ref().and_then(E7::place).or_else(|| {
                e7(visit.center_lat_e7, visit.center_lng_e7).and_then(|(a, b)| flat(a, b))
            });
            self.stay(from, to, place);
        }
        if let Some(segment) = &object.activity_segment {
            let (from, to) = segment.duration.as_ref().map_or((None, None), Duration::ends);
            self.point(from, segment.start_location.as_ref().and_then(E7::place));
            self.point(to, segment.end_location.as_ref().and_then(E7::place));
            for point in segment.simplified_raw_path.iter().flat_map(|path| &path.points) {
                let at = stamp(point.timestamp.as_deref(), point.timestamp_ms.as_deref());
                self.point(at, e7(point.lat_e7, point.lng_e7).and_then(|(a, b)| flat(a, b)));
            }
        }
    }

    fn segment(&mut self, segment: &Segment) {
        let from = segment.start_time.as_deref().and_then(Moment::parse);
        let to = segment.end_time.as_deref().and_then(Moment::parse);
        if let Some(visit) = &segment.visit {
            let place = visit.top_candidate.as_ref().and_then(|c| c.place_location.as_ref());
            self.stay(from, to, place.and_then(LatLng::place));
        }
        if let Some(activity) = &segment.activity {
            self.point(from, activity.start.as_ref().and_then(LatLng::place));
            self.point(to, activity.end.as_ref().and_then(LatLng::place));
        }
        for step in &segment.timeline_path {
            let at = step.time.as_deref().and_then(Moment::parse).or_else(|| {
                let minutes = step.duration_minutes_offset_from_start_time.as_ref()?.number()?;
                from.map(|from| from.later(minutes))
            });
            self.point(at, step.point.as_deref().and_then(coordinates));
        }
    }

    fn signal(&mut self, position: &Position) {
        if position.accuracy_meters.is_some_and(|metres| metres > ROUGHEST_METRES) {
            return;
        }
        let at = position.timestamp.as_deref().and_then(Moment::parse);
        let place =
            position.lat_lng.as_deref().and_then(coordinates).and_then(|p| {
                Place::try_new(p.latitude(), p.longitude(), position.altitude_meters)
            });
        self.point(at, place);
    }
}

/// A moment of universal time, with how far ahead of it the clocks were
/// where it was recorded, if that was said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    utc: UtcSecond,
    ahead: Option<i64>,
}

impl Moment {
    /// An RFC 3339 time. One in `Z` says nothing of the local clock.
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let parsed = OffsetDateTime::parse(text, &Rfc3339).ok()?;
        let zoned = !text.ends_with(['Z', 'z']);
        let ahead = zoned.then(|| i64::from(parsed.offset().whole_seconds()));
        Some(Self { utc: UtcSecond::from_unix(parsed.unix_timestamp()), ahead })
    }

    fn zone(self) -> Option<(UtcSecond, i64)> {
        self.ahead.map(|ahead| (self.utc, ahead))
    }

    #[expect(clippy::cast_possible_truncation, reason = "minutes into a day's segment are small")]
    fn later(self, minutes: f64) -> Self {
        let seconds = (minutes * 60.0).round() as i64;
        Self { utc: UtcSecond::from_unix(self.utc.unix() + seconds), ..self }
    }
}

/// A time given as RFC 3339 text, or as milliseconds since 1970 in older
/// files.
fn stamp(text: Option<&str>, millis: Option<&str>) -> Option<Moment> {
    text.and_then(Moment::parse).or_else(|| {
        let millis: i64 = millis?.trim().parse().ok()?;
        Some(Moment { utc: UtcSecond::from_unix(millis.div_euclid(1_000)), ahead: None })
    })
}

/// Degrees from Google's ten-millionths. Some old files wrote southern
/// and western ones as if unsigned 32-bit numbers.
#[expect(clippy::cast_precision_loss, reason = "ten-millionths of a degree fit a double exactly")]
fn e7(latitude: Option<i64>, longitude: Option<i64>) -> Option<(f64, f64)> {
    let signed = |value: i64, most: i64| if value > most { value - (1 << 32) } else { value };
    let latitude = signed(latitude?, 900_000_000) as f64 / 1e7;
    let longitude = signed(longitude?, 1_800_000_000) as f64 / 1e7;
    Some((latitude, longitude))
}

fn flat(latitude: f64, longitude: f64) -> Option<Place> {
    Place::try_new(latitude, longitude, None)
}

/// A place written as `48.8584\u{b0}, 2.2945\u{b0}` on Android or `geo:48.8584,2.2945`
/// on iPhone.
fn coordinates(text: &str) -> Option<Place> {
    let text = text.trim();
    let text = text.strip_prefix("geo:").unwrap_or(text);
    let (latitude, longitude) = text.split_once(',')?;
    let degrees = |part: &str| part.trim().trim_end_matches('\u{b0}').trim().parse::<f64>().ok();
    flat(degrees(latitude)?, degrees(longitude)?)
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Export {
    locations: Fixes,
    timeline_objects: Vec<TimelineObject>,
    semantic_segments: Vec<Segment>,
    raw_signals: Vec<Signal>,
}

/// One fix of a Takeout's `Records.json`.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    latitude_e7: Option<i64>,
    longitude_e7: Option<i64>,
    accuracy: Option<f64>,
    altitude: Option<f64>,
    timestamp: Option<String>,
    timestamp_ms: Option<String>,
}

impl Record {
    /// When and where the phone was, unless the fix is too rough.
    fn fix(&self) -> Option<(Moment, Place)> {
        if self.accuracy.is_some_and(|metres| metres > ROUGHEST_METRES) {
            return None;
        }
        let at = stamp(self.timestamp.as_deref(), self.timestamp_ms.as_deref())?;
        let (latitude, longitude) = e7(self.latitude_e7, self.longitude_e7)?;
        Some((at, Place::try_new(latitude, longitude, self.altitude)?))
    }
}

/// The fixes of a `Records.json`, kept as each is read: a heavy user's
/// file holds tens of millions, too many to hold as read first.
#[derive(Default)]
struct Fixes(Vec<(Moment, Place)>);

impl<'de> Deserialize<'de> for Fixes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(FixesVisitor)
    }
}

struct FixesVisitor;

impl<'de> Visitor<'de> for FixesVisitor {
    type Value = Fixes;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a list of locations")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut records: A) -> Result<Fixes, A::Error> {
        let mut fixes = Vec::with_capacity(records.size_hint().unwrap_or(0));
        while let Some(record) = records.next_element::<Record>()? {
            fixes.extend(record.fix());
        }
        Ok(Fixes(fixes))
    }
}

/// One entry of a Takeout's monthly semantic files.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct TimelineObject {
    place_visit: Option<PlaceVisit>,
    activity_segment: Option<ActivitySegment>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PlaceVisit {
    location: Option<E7>,
    center_lat_e7: Option<i64>,
    center_lng_e7: Option<i64>,
    duration: Option<Duration>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ActivitySegment {
    start_location: Option<E7>,
    end_location: Option<E7>,
    duration: Option<Duration>,
    simplified_raw_path: Option<RawPath>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct E7 {
    latitude_e7: Option<i64>,
    longitude_e7: Option<i64>,
}

impl E7 {
    fn place(&self) -> Option<Place> {
        e7(self.latitude_e7, self.longitude_e7).and_then(|(a, b)| flat(a, b))
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Duration {
    start_timestamp: Option<String>,
    end_timestamp: Option<String>,
    start_timestamp_ms: Option<String>,
    end_timestamp_ms: Option<String>,
}

impl Duration {
    fn ends(&self) -> (Option<Moment>, Option<Moment>) {
        (
            stamp(self.start_timestamp.as_deref(), self.start_timestamp_ms.as_deref()),
            stamp(self.end_timestamp.as_deref(), self.end_timestamp_ms.as_deref()),
        )
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawPath {
    points: Vec<RawPoint>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawPoint {
    lat_e7: Option<i64>,
    lng_e7: Option<i64>,
    timestamp: Option<String>,
    timestamp_ms: Option<String>,
}

/// One entry of a phone's `Timeline.json`.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Segment {
    start_time: Option<String>,
    end_time: Option<String>,
    visit: Option<Visit>,
    activity: Option<Activity>,
    timeline_path: Vec<Step>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Visit {
    top_candidate: Option<Candidate>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Candidate {
    place_location: Option<LatLng>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Activity {
    start: Option<LatLng>,
    end: Option<LatLng>,
}

/// A place as text on iPhone, or in an object on Android.
#[derive(Deserialize)]
#[serde(untagged)]
enum LatLng {
    Text(String),
    Object {
        #[serde(rename = "latLng")]
        lat_lng: String,
    },
}

impl LatLng {
    fn place(&self) -> Option<Place> {
        match self {
            Self::Text(text) | Self::Object { lat_lng: text } => coordinates(text),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Step {
    point: Option<String>,
    time: Option<String>,
    duration_minutes_offset_from_start_time: Option<Loose>,
}

/// A number, which iPhone exports write as text.
#[derive(Deserialize)]
#[serde(untagged)]
enum Loose {
    Number(f64),
    Text(String),
}

impl Loose {
    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Text(text) => text.trim().parse().ok(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Signal {
    position: Option<Position>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Position {
    #[serde(rename = "LatLng")]
    lat_lng: Option<String>,
    accuracy_meters: Option<f64>,
    altitude_meters: Option<f64>,
    timestamp: Option<String>,
}

#[cfg(test)]
mod tests;
