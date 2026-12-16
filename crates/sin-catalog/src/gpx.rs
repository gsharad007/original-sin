//! Geotagging from a GPS track or a location history: match each photo's
//! capture time to where the track was.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use sin_cast::NearestFrom;
use sin_core::{LocalSecond, Place, UtcSecond};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Where the track was at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackPoint {
    /// When.
    pub at: UtcSecond,
    /// Where.
    pub place: Place,
}

/// A place someone stayed at from one time to another, as a location
/// history says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stay {
    /// When the stay began.
    pub from: UtcSecond,
    /// When it ended.
    pub to: UtcSecond,
    /// Where it was.
    pub place: Place,
}

/// Where someone was over time: points of a GPS track, places stayed at, and
/// the clocks of the places passed through.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    points: Vec<TrackPoint>,
    stays: Vec<Stay>,
    /// From when the clocks where the track went were how many seconds
    /// ahead of universal time, oldest first, as a location history
    /// recorded them; GPX files say nothing of it.
    zones: Vec<(UtcSecond, i64)>,
    /// Whether its points come every few minutes, as a phone's location
    /// history records them, rather than every few seconds.
    sparse: bool,
}

/// How the camera clock relates to the track's UTC clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// Seconds the camera's wall clock is ahead of UTC (its time zone plus any drift).
    pub ahead_of_utc: i64,
    /// The furthest a photo may be from a track point and still be placed.
    pub max_gap: i64,
}

impl Clock {
    /// How far a photo may be from a point of a GPS logger's track and
    /// still be placed by it.
    pub const GPS_REACH: i64 = 300;
}

impl Default for Clock {
    fn default() -> Self {
        Self { ahead_of_utc: 0, max_gap: Self::GPS_REACH }
    }
}

/// The points read so far, the one being read and the field inside it.
struct Gathering {
    /// The points read whole.
    points: Vec<TrackPoint>,
    /// The point whose fields are being read.
    pending: Option<Pending>,
    /// The field whose text comes next.
    field: Field,
}

impl Gathering {
    /// Takes in one event of the file.
    fn take(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) if is_point(&tag) => self.pending = Some(start_point(&tag)),
            Event::Empty(tag) if is_point(&tag) => self.points.extend(finish(&start_point(&tag))),
            Event::Start(tag) => self.field = field_of(&tag),
            Event::Text(text) => fill(self.pending.as_mut(), self.field, &text),
            Event::End(tag) if is_point_name(tag.local_name().as_ref()) => {
                self.points.extend(self.pending.take().as_ref().and_then(finish));
            }
            Event::End(_) => self.field = Field::None,
            _ => {}
        }
    }
}

#[derive(Default)]
struct Pending {
    latitude: Option<f64>,
    longitude: Option<f64>,
    elevation: Option<f64>,
    time: Option<UtcSecond>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    None,
    Time,
    Elevation,
}

/// How far a photo may be from a point of a sparse track and still be
/// placed by it.
const SPARSE_REACH: i64 = 30 * 60;
/// Two points at most this far apart, in kilometres, are one place: who
/// was there before and after was there between.
const STILL_KM: f64 = 0.25;
/// The longest time between two points at one place that is taken as
/// having stayed there.
const STILL_SECONDS: i64 = 12 * 3_600;

impl Track {
    /// A track through these points, in time order.
    #[must_use]
    pub fn new(points: Vec<TrackPoint>) -> Self {
        Self::history(points, Vec::new(), Vec::new(), false)
    }

    /// A track of points, places stayed at and the clocks recorded along
    /// it, put in order.
    pub(crate) fn history(
        mut points: Vec<TrackPoint>,
        mut stays: Vec<Stay>,
        mut zones: Vec<(UtcSecond, i64)>,
        sparse: bool,
    ) -> Self {
        points.sort_by_key(|p| p.at);
        points.dedup_by_key(|p| p.at);
        stays.retain(|stay| stay.from <= stay.to);
        stays.sort_by_key(|stay| (stay.from, stay.to));
        zones.sort_unstable();
        zones.dedup_by(|later, earlier| later.1 == earlier.1);
        Self { points, stays, zones, sparse }
    }

    /// Several tracks as one, such as a month of location history each.
    #[must_use]
    pub fn join(tracks: impl IntoIterator<Item = Self>) -> Self {
        let (mut points, mut stays, mut zones, mut sparse) =
            (Vec::new(), Vec::new(), Vec::new(), false);
        for track in tracks {
            points.extend(track.points);
            stays.extend(track.stays);
            zones.extend(track.zones);
            sparse |= track.sparse;
        }
        Self::history(points, stays, zones, sparse)
    }

    /// The track a GPX file holds; empty if it holds none.
    #[must_use]
    pub fn parse_gpx(text: &str) -> Self {
        let mut reader = Reader::from_str(text);
        let mut gathering = Gathering { points: Vec::new(), pending: None, field: Field::None };
        while let Ok(event) = reader.read_event() {
            if matches!(event, Event::Eof) {
                break;
            }
            gathering.take(event);
        }
        Self::new(gathering.points)
    }

    /// Its points, in time order.
    #[must_use]
    pub const fn points(&self) -> &[TrackPoint] {
        self.points.as_slice()
    }

    /// Its stays, in time order.
    #[must_use]
    pub const fn stays(&self) -> &[Stay] {
        self.stays.as_slice()
    }

    /// Whether it has neither points nor stays.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.points.is_empty() && self.stays.is_empty()
    }

    /// From the first moment it knows of to the last.
    #[must_use]
    pub fn span(&self) -> Option<(UtcSecond, UtcSecond)> {
        let starts = self.points.iter().map(|p| p.at).chain(self.stays.iter().map(|s| s.from));
        let ends = self.points.iter().map(|p| p.at).chain(self.stays.iter().map(|s| s.to));
        Some((starts.min()?, ends.max()?))
    }

    /// How far a photo may be from a point and still be placed by it.
    #[must_use]
    pub const fn reach(&self) -> i64 {
        if self.sparse { SPARSE_REACH } else { Clock::GPS_REACH }
    }

    /// How many seconds ahead of universal time the clocks were where the
    /// track was when they read `local`, if the track recorded its clocks.
    #[must_use]
    pub fn ahead_at(&self, local: LocalSecond) -> Option<i64> {
        let zones = &self.zones;
        zones.iter().enumerate().find_map(|(at, &(from, ahead))| {
            let moment = local.unix() - ahead;
            let started = at == 0 || from.unix() <= moment;
            let ended = zones.get(at + 1).is_some_and(|(next, _)| next.unix() <= moment);
            (started && !ended).then_some(ahead)
        })
    }

    /// Where the camera was when it took a photo at `local`, if the track knows.
    #[must_use]
    pub fn locate(&self, local: LocalSecond, clock: Clock) -> Option<Place> {
        let at = local.unix() - clock.ahead_of_utc;
        self.locate_at(UtcSecond::from_unix(at), clock.max_gap)
    }

    /// Where the track was at a moment of universal time, if it knows: a
    /// place stayed at then, a point then or between two close ones, the
    /// one place before and after, or the nearest point within `max_gap`
    /// seconds.
    #[must_use]
    pub fn locate_at(&self, at: UtcSecond, max_gap: i64) -> Option<Place> {
        if let Some(stay) = self.stay_at(at) {
            return Some(stay.place);
        }
        let at = at.unix();
        let after = self.points.partition_point(|p| p.at.unix() < at);
        let next = self.points.get(after);
        let previous = after.checked_sub(1).and_then(|i| self.points.get(i));
        match (previous, next) {
            (_, Some(next)) if next.at.unix() == at => Some(next.place),
            (Some(a), Some(b)) if b.at.unix() - a.at.unix() <= max_gap || still(a, b) => {
                interpolate(a, b, at)
            }
            _ => nearest([previous, next], at, max_gap),
        }
    }

    fn stay_at(&self, at: UtcSecond) -> Option<&Stay> {
        let started = self.stays.partition_point(|stay| stay.from <= at);
        self.stays.iter().take(started).rev().take(8).find(|stay| at <= stay.to)
    }
}

/// Whether two points were at one place, not long apart.
fn still(a: &TrackPoint, b: &TrackPoint) -> bool {
    let (from, to) = (a.place, b.place);
    b.at.unix() - a.at.unix() <= STILL_SECONDS
        && crate::places::distance_km(
            (from.latitude(), from.longitude()),
            (to.latitude(), to.longitude()),
        ) <= STILL_KM
}

fn nearest(candidates: [Option<&TrackPoint>; 2], at: i64, max_gap: i64) -> Option<Place> {
    candidates
        .into_iter()
        .flatten()
        .map(|p| ((p.at.unix() - at).abs(), p.place))
        .filter(|(gap, _)| *gap <= max_gap)
        .min_by_key(|(gap, _)| *gap)
        .map(|(_, place)| place)
}

fn interpolate(a: &TrackPoint, b: &TrackPoint, at: i64) -> Option<Place> {
    let share = f64::nearest_from(at - a.at.unix()) / f64::nearest_from(b.at.unix() - a.at.unix());
    let mix = |x: f64, y: f64| (y - x).mul_add(share, x);
    let altitude = a.place.altitude().zip(b.place.altitude()).map(|(x, y)| mix(x, y));
    Place::try_new(
        mix(a.place.latitude(), b.place.latitude()),
        mix(a.place.longitude(), b.place.longitude()),
        altitude,
    )
}

fn is_point_name(local: &str) -> bool {
    matches!(local, "trkpt" | "rtept" | "wpt")
}

fn is_point(tag: &BytesStart<'_>) -> bool {
    is_point_name(tag.local_name().as_ref())
}

fn start_point(tag: &BytesStart<'_>) -> Pending {
    let mut pending = Pending::default();
    for attr in tag.attributes().flatten() {
        let value = attr.value.trim().parse::<f64>().ok();
        match attr.key.local_name().as_ref() {
            "lat" => pending.latitude = value,
            "lon" => pending.longitude = value,
            _ => {}
        }
    }
    pending
}

fn field_of(tag: &BytesStart<'_>) -> Field {
    match tag.local_name().as_ref() {
        "time" => Field::Time,
        "ele" => Field::Elevation,
        _ => Field::None,
    }
}

fn fill(pending: Option<&mut Pending>, field: Field, text: &str) {
    let Some(pending) = pending else { return };
    match field {
        Field::Time => pending.time = parse_time(text),
        Field::Elevation => pending.elevation = text.trim().parse().ok(),
        Field::None => {}
    }
}

fn finish(pending: &Pending) -> Option<TrackPoint> {
    let place = Place::try_new(pending.latitude?, pending.longitude?, pending.elevation)?;
    Some(TrackPoint { at: pending.time?, place })
}

pub(crate) fn parse_time(text: &str) -> Option<UtcSecond> {
    let parsed = OffsetDateTime::parse(text.trim(), &Rfc3339).ok()?;
    Some(UtcSecond::from_unix(parsed.unix_timestamp()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GPX: &str = r#"<?xml version="1.0"?><gpx xmlns="http://www.topografix.com/GPX/1/1"><trk><trkseg>
<trkpt lat="10.0" lon="20.0"><ele>100</ele><time>2024-05-01T10:00:00Z</time></trkpt>
<trkpt lat="10.1" lon="20.2"><ele>200</ele><time>2024-05-01T10:02:00Z</time></trkpt>
<trkpt lat="11.0" lon="21.0"><time>2024-05-01T11:00:00.500+00:00</time></trkpt>
<trkpt lat="bad" lon="1"><time>2024-05-01T12:00:00Z</time></trkpt>
<trkpt lat="1" lon="1"/>
</trkseg></trk><wpt lat="5" lon="5"><time>2024-04-30T00:00:00Z</time></wpt></gpx>"#;

    fn local(text: &str) -> LocalSecond {
        LocalSecond::parse_exif(text).expect("time")
    }

    fn close(place: Option<Place>, lat: f64, lon: f64) -> bool {
        place.is_some_and(|p| {
            (p.latitude() - lat).abs() < 1e-6 && (p.longitude() - lon).abs() < 1e-6
        })
    }

    #[test]
    fn a_gpx_file_yields_its_timed_points_in_order() {
        let track = Track::parse_gpx(GPX);
        assert_eq!(track.points().len(), 4);
        assert!((track.points()[0].place.latitude() - 5.0).abs() < 1e-9);
        assert_eq!(track.points()[1].place.altitude(), Some(100.0));
        assert!(track.span().is_some() && !track.is_empty());
    }

    #[test]
    fn a_photo_between_two_close_points_is_interpolated() {
        let track = Track::parse_gpx(GPX);
        let place = track.locate(local("2024:05:01 10:01:00"), Clock::default());
        assert!(close(place, 10.05, 20.1));
        assert_eq!(place.and_then(Place::altitude), Some(150.0));
    }

    #[test]
    fn the_camera_time_zone_is_taken_into_account() {
        let track = Track::parse_gpx(GPX);
        let clock = Clock { ahead_of_utc: 2 * 3600, ..Clock::default() };
        assert!(close(track.locate(local("2024:05:01 12:00:00"), clock), 10.0, 20.0));
    }

    #[test]
    fn a_photo_near_one_end_of_a_long_gap_takes_the_nearest_point() {
        let track = Track::parse_gpx(GPX);
        let place = track.locate(local("2024:05:01 10:04:00"), Clock::default());
        assert!(close(place, 10.1, 20.2));
        assert!(close(track.locate(local("2024:05:01 10:58:00"), Clock::default()), 11.0, 21.0));
    }

    #[test]
    fn a_photo_far_from_the_track_is_not_placed() {
        let track = Track::parse_gpx(GPX);
        assert_eq!(track.locate(local("2024:05:01 10:30:00"), Clock::default()), None);
        assert_eq!(track.locate(local("2025:01:01 00:00:00"), Clock::default()), None);
        assert_eq!(Track::default().locate(local("2025:01:01 00:00:00"), Clock::default()), None);
    }

    fn point(at: i64, latitude: f64, longitude: f64) -> TrackPoint {
        let place = Place::try_new(latitude, longitude, None).expect("place");
        TrackPoint { at: UtcSecond::from_unix(at), place }
    }

    #[test]
    fn a_photo_between_two_far_apart_points_at_one_place_is_placed_there() {
        let track = Track::new(vec![point(0, 48.0, 2.0), point(4 * 3_600, 48.0005, 2.0)]);
        assert!(close(track.locate_at(UtcSecond::from_unix(7_200), 300), 48.000_25, 2.0));
        let moved = Track::new(vec![point(0, 48.0, 2.0), point(4 * 3_600, 48.1, 2.0)]);
        assert_eq!(moved.locate_at(UtcSecond::from_unix(7_200), 300), None);
        let days = Track::new(vec![point(0, 48.0, 2.0), point(13 * 3_600, 48.0, 2.0)]);
        assert_eq!(days.locate_at(UtcSecond::from_unix(7_200), 300), None);
    }

    #[test]
    fn a_place_stayed_at_places_photos_taken_while_there() {
        let place = Place::try_new(1.0, 2.0, None).expect("place");
        let stay = Stay { from: UtcSecond::from_unix(100), to: UtcSecond::from_unix(900), place };
        let backwards =
            Stay { from: UtcSecond::from_unix(50), to: UtcSecond::from_unix(10), place };
        let track =
            Track::history(vec![point(1_000, 5.0, 5.0)], vec![stay, backwards], vec![], true);
        assert_eq!(track.stays(), [stay]);
        assert_eq!(track.locate_at(UtcSecond::from_unix(500), 60), Some(place));
        assert_eq!(track.locate_at(UtcSecond::from_unix(20), 60), None);
        assert!(close(track.locate_at(UtcSecond::from_unix(960), 60), 5.0, 5.0));
        assert_eq!(track.span(), Some((UtcSecond::from_unix(100), UtcSecond::from_unix(1_000))));
    }

    #[test]
    fn months_of_history_join_into_one_track() {
        let zone = |at: i64, ahead: i64| (UtcSecond::from_unix(at), ahead);
        let may = Track::history(vec![point(10, 1.0, 1.0)], vec![], vec![zone(10, 3_600)], true);
        let june = Track::history(vec![point(20, 2.0, 2.0)], vec![], vec![zone(20, 7_200)], true);
        let gps = Track::new(vec![point(5, 0.5, 0.5)]);
        let joined = Track::join([june, may, gps.clone()]);
        assert_eq!(joined.points().len(), 3);
        assert_eq!((joined.reach(), gps.reach()), (1_800, 300));
        assert_eq!(joined.zones, [zone(10, 3_600), zone(20, 7_200)]);
    }

    #[test]
    fn the_clocks_a_history_recorded_tell_photos_apart_across_a_change() {
        let zone = |at: i64, ahead: i64| (UtcSecond::from_unix(at), ahead);
        let zones = vec![zone(0, 3_600), zone(50_000, 3_600), zone(100_000, -18_000)];
        let track = Track::history(vec![point(0, 1.0, 1.0)], vec![], zones, true);
        assert_eq!(track.zones.len(), 2);
        let local = |seconds: i64| LocalSecond::from_unix(seconds);
        assert_eq!(track.ahead_at(local(3_600)), Some(3_600));
        assert_eq!(track.ahead_at(local(-50_000)), Some(3_600));
        assert_eq!(track.ahead_at(local(200_000)), Some(-18_000));
        assert_eq!(Track::new(vec![point(0, 1.0, 1.0)]).ahead_at(local(0)), None);
    }

    #[test]
    fn times_must_be_proper_rfc3339() {
        assert!(parse_time("2024-05-01T10:00:00Z").is_some());
        assert!(parse_time("yesterday").is_none());
    }
}
