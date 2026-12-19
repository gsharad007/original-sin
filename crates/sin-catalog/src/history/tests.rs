use sin_core::LocalSecond;

use super::*;
use crate::gpx::Clock;

fn read(text: &str) -> Track {
    parse(text.as_bytes()).expect("a location history")
}

fn at(text: &str) -> UtcSecond {
    Moment::parse(text).expect("a time").utc
}

fn near(place: Option<Place>, latitude: f64, longitude: f64) -> bool {
    place.is_some_and(|p| {
        (p.latitude() - latitude).abs() < 1e-6 && (p.longitude() - longitude).abs() < 1e-6
    })
}

const RECORDS: &str = r#"{"locations": [
    {"latitudeE7": 488584000, "longitudeE7": 22945000, "accuracy": 20, "altitude": 35,
        "timestamp": "2019-05-01T10:00:00.250Z"},
    {"latitudeE7": 488600000, "longitudeE7": 22950000, "accuracy": 5000,
        "timestamp": "2019-05-01T10:01:00Z"},
    {"latitudeE7": 4294067296, "longitudeE7": 4284967296, "timestampMs": "1556705100000"},
    {"activity": [], "timestamp": "2019-05-01T10:06:00Z"}
]}"#;

#[test]
fn records_give_points_and_leave_out_rough_ones() {
    let track = read(RECORDS);
    assert_eq!(track.points().len(), 2);
    let first = track.points()[0];
    assert_eq!(first.at, at("2019-05-01T10:00:00Z"));
    assert_eq!(first.place.altitude(), Some(35.0));
    let second = track.points()[1].place;
    assert!(near(Some(second), -0.09, -0.999_999_9 - 0.000_000_1), "{second:?}");
    assert_eq!(track.points()[1].at.unix(), 1_556_705_100);
    assert_eq!(track.reach(), 30 * 60);
}

const SEMANTIC: &str = r#"{"timelineObjects": [
    {"placeVisit": {"location": {"latitudeE7": 515007000, "longitudeE7": -1246000, "name": "Big Ben"},
    "duration": {"startTimestamp": "2020-07-04T09:00:00Z", "endTimestamp": "2020-07-04T11:30:00Z"}}},
    {"placeVisit": {"centerLatE7": 515033000, "centerLngE7": -1196000,
    "duration": {"startTimestampMs": "1593867600000", "endTimestampMs": "1593871200000"}}},
    {"activitySegment": {"startLocation": {"latitudeE7": 515007000, "longitudeE7": -1246000},
    "endLocation": {"latitudeE7": 515033000, "longitudeE7": -1196000},
    "duration": {"startTimestamp": "2020-07-04T11:30:00Z", "endTimestamp": "2020-07-04T11:50:00Z"},
    "waypointPath": {"waypoints": [{"latE7": 1, "lngE7": 1}]},
    "simplifiedRawPath": {"points": [{"latE7": 515020000, "lngE7": -1220000,
            "timestamp": "2020-07-04T11:40:00Z", "accuracyMeters": 10}]}}}
]}"#;

#[test]
fn semantic_files_give_places_stayed_at_and_the_way_between() {
    let track = read(SEMANTIC);
    assert_eq!(track.stays().len(), 2);
    assert_eq!(track.points().len(), 3);
    let noon = at("2020-07-04T10:15:00Z");
    assert!(near(track.locate_at(noon, track.reach()), 51.5007, -0.1246));
    let later = UtcSecond::from_unix(1_593_869_000);
    assert!(near(track.locate_at(later, track.reach()), 51.5033, -0.1196));
    let walking = at("2020-07-04T11:40:00Z");
    assert!(near(track.locate_at(walking, track.reach()), 51.502, -0.122));
}

const ANDROID: &str = concat!(
    r#"{"semanticSegments": [
    {"startTime": "2024-08-10T09:00:00.000+02:00", "endTime": "2024-08-10T12:00:00.000+02:00",
        "startTimeTimezoneUtcOffsetMinutes": 120,
        "visit": {"hierarchyLevel": 0, "probability": 0.9,
            "topCandidate": {"placeId": "x", "placeLocation": {"latLng": "41.4036"#,
    "\u{b0}",
    r#", 2.1744"#,
    "\u{b0}",
    r#""}}}},
    {"startTime": "2024-08-10T12:00:00.000+02:00", "endTime": "2024-08-10T12:30:00.000+02:00",
        "activity": {"start": {"latLng": "41.4036"#,
    "\u{b0}",
    r#", 2.1744"#,
    "\u{b0}",
    r#""}, "end": {"latLng": "41.3851"#,
    "\u{b0}",
    r#", 2.1734"#,
    "\u{b0}",
    r#""},
            "topCandidate": {"type": "WALKING"}}},
    {"startTime": "2024-08-10T12:00:00.000+02:00", "endTime": "2024-08-10T14:00:00.000+02:00",
        "timelinePath": [{"point": "41.3900"#,
    "\u{b0}",
    r#", 2.1740"#,
    "\u{b0}",
    r#"", "time": "2024-08-10T12:15:00.000+02:00"}]}
    ],
    "rawSignals": [
        {"position": {"LatLng": "41.3851"#,
    "\u{b0}",
    r#", 2.1734"#,
    "\u{b0}",
    r#"", "accuracyMeters": 12, "altitudeMeters": 20.5,
            "source": "WIFI", "timestamp": "2024-08-10T13:00:00.000+02:00"}},
        {"position": {"LatLng": "41.0"#,
    "\u{b0}",
    r#", 2.0"#,
    "\u{b0}",
    r#"", "accuracyMeters": 3000,
            "timestamp": "2024-08-10T13:30:00.000+02:00"}},
        {"wifiScan": {"deliveryTime": "2024-08-10T13:00:00.000+02:00"}}
    ],
    "userLocationProfile": {"frequentPlaces": []}}"#
);

#[test]
fn a_phone_timeline_gives_visits_walks_paths_and_signals() {
    let track = read(ANDROID);
    assert_eq!(track.stays().len(), 1);
    assert_eq!(track.points().len(), 4, "{:?}", track.points());
    let morning = at("2024-08-10T08:00:00Z");
    assert!(near(track.locate_at(morning, track.reach()), 41.4036, 2.1744));
    let signal = track.points().last().expect("a signal");
    assert_eq!(signal.place.altitude(), Some(20.5));
}

#[test]
fn a_phone_timeline_says_what_the_clocks_read_there() {
    let track = read(ANDROID);
    let ten = LocalSecond::parse_exif("2024:08:10 10:00:00").expect("time");
    assert_eq!(track.ahead_at(ten), Some(2 * 3_600));
    let clock = Clock { ahead_of_utc: 2 * 3_600, max_gap: track.reach() };
    assert!(near(track.locate(ten, clock), 41.4036, 2.1744));
}

const IPHONE: &str = "\u{feff}\n  [
    {\"endTime\": \"2023-02-01T12:00:00.000-05:00\", \"startTime\": \"2023-02-01T10:00:00.000-05:00\",
        \"visit\": {\"hierarchyLevel\": \"0\", \"topCandidate\": {\"probability\": \"0.8\",
            \"placeLocation\": \"geo:40.748400,-73.985700\"}}},
    {\"endTime\": \"2023-02-01T13:00:00.000-05:00\", \"startTime\": \"2023-02-01T12:00:00.000-05:00\",
        \"activity\": {\"start\": \"geo:40.748400,-73.985700\", \"end\": \"geo:40.758000,-73.985500\"}},
    {\"endTime\": \"2023-02-01T14:00:00.000-05:00\", \"startTime\": \"2023-02-01T12:00:00.000-05:00\",
        \"timelinePath\": [{\"point\": \"geo:40.752000,-73.985600\",
            \"durationMinutesOffsetFromStartTime\": \"30\"},
            {\"point\": \"geo:40.753000,-73.985600\", \"durationMinutesOffsetFromStartTime\": 45}]}
]";

#[test]
fn an_iphone_timeline_writes_places_and_minutes_as_text() {
    let track = read(IPHONE);
    assert_eq!((track.stays().len(), track.points().len()), (1, 4));
    let half_past = at("2023-02-01T12:30:00-05:00");
    assert!(
        track.points().iter().any(|p| p.at == half_past && near(Some(p.place), 40.752, -73.9856))
    );
    let eleven = LocalSecond::parse_exif("2023:02:01 11:00:00").expect("time");
    assert_eq!(track.ahead_at(eleven), Some(-5 * 3_600));
}

#[test]
fn what_is_not_a_location_history_is_refused() {
    assert!(parse(&b"not json"[..]).is_err());
    assert!(parse(&b""[..]).is_err());
    assert!(parse(&b"   "[..]).is_err());
    let empty = read("{}");
    assert!(empty.is_empty() && empty.span().is_none());
}

#[test]
fn times_in_z_say_nothing_of_the_clock() {
    let zulu = Moment::parse("2024-01-01T00:00:00Z").expect("time");
    let zoned = Moment::parse("2024-01-01T01:00:00+01:00").expect("time");
    assert_eq!((zulu.utc, zulu.ahead), (zoned.utc, None));
    assert_eq!(zoned.ahead, Some(3_600));
    assert!(Moment::parse("soon").is_none());
    assert_eq!(stamp(None, Some("x")), None);
}

#[test]
fn places_are_read_in_both_ways_of_writing_them() {
    assert!(near(coordinates("48.8584\u{b0}, 2.2945\u{b0}"), 48.8584, 2.2945));
    assert!(near(coordinates(" geo:-33.8568,151.2153 "), -33.8568, 151.2153));
    assert_eq!(coordinates("48.8584\u{b0}"), None);
    assert_eq!(coordinates("91\u{b0}, 0\u{b0}"), None);
}
