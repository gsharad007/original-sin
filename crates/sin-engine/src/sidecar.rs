use serde::Deserialize;
use sin_core::{Google, Place, UtcSecond};

use crate::video::told;

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "photoTakenTime")]
    taken: Option<Stamp>,
    #[serde(rename = "geoData")]
    geo: Option<Geo>,
    #[serde(rename = "geoDataExif")]
    geo_exif: Option<Geo>,
    description: Option<String>,
    trashed: Option<serde_json::Value>,
}

#[derive(Deserialize)]
pub(crate) struct Stamp {
    timestamp: String,
}

impl Stamp {
    pub(crate) fn second(self) -> Option<UtcSecond> {
        self.timestamp.parse().ok().and_then(told)
    }
}

#[derive(Deserialize)]
struct Geo {
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    altitude: Option<f64>,
}

/// What the file beside a photo says of it; nothing if it cannot be read.
pub(crate) fn parse(json: &str) -> Google {
    let Ok(raw) = serde_json::from_str::<Raw>(json) else { return Google::default() };
    let places = [raw.geo, raw.geo_exif].into_iter().flatten();
    let mut places =
        places.filter_map(|geo| Place::try_new(geo.latitude, geo.longitude, geo.altitude));
    let caption = raw.description.map(|text| text.trim().to_owned());
    Google {
        taken: raw.taken.and_then(Stamp::second),
        place: places.next(),
        caption: caption.filter(|text| !text.is_empty()),
        is_trashed: raw.trashed == Some(serde_json::Value::Bool(true)),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn arbitrary_text_never_panics(text in "\\PC{0,200}") {
            let _ = parse(&text);
        }

        #[test]
        fn a_written_sidecar_reads_back(
            seconds in 0i64..4_102_444_800,
            latitude in -90.0f64..=90.0,
            longitude in -180.0f64..=180.0,
            words in "[a-z ]{0,20}",
        ) {
            let json = serde_json::json!({
                "photoTakenTime": {"timestamp": seconds.to_string()},
                "geoData": {"latitude": latitude, "longitude": longitude, "altitude": 3.0},
                "description": words,
            });
            let found = parse(&json.to_string());
            prop_assert_eq!(found.taken, Some(UtcSecond::from_unix(seconds)));
            prop_assert_eq!(found.caption.is_some(), !words.trim().is_empty());
            let unset = latitude == 0.0 && longitude == 0.0;
            prop_assert_eq!(found.place.is_some(), !unset);
        }
    }

    #[test]
    fn a_photo_in_the_bin_is_said_to_be_and_an_odd_word_loses_no_date() {
        let trashed = |value: &str| {
            let json = format!(r#"{{"photoTakenTime":{{"timestamp":"9"}},"trashed":{value}}}"#);
            let found = parse(&json);
            assert_eq!(found.taken, Some(UtcSecond::from_unix(9)));
            found.is_trashed
        };
        assert_eq!(["true", "false", "\"yes\"", "null"].map(trashed), [true, false, false, false]);
    }

    #[test]
    fn a_time_no_calendar_has_is_no_time() {
        let taken = |timestamp: i64| {
            parse(&format!(r#"{{"photoTakenTime":{{"timestamp":"{timestamp}"}}}}"#)).taken
        };
        assert_eq!([i64::MIN, i64::MAX, 300_000_000_000].map(taken), [None; 3]);
        assert_eq!(taken(-86_400), Some(UtcSecond::from_unix(-86_400)));
    }

    #[test]
    fn an_unset_place_falls_back_to_the_exif_copy() {
        let json = r#"{"geoData":{"latitude":0.0,"longitude":0.0},
            "geoDataExif":{"latitude":10.5,"longitude":20.5,"altitude":1.0}}"#;
        let place = parse(json).place.expect("fallback place");
        assert!((place.latitude() - 10.5).abs() < 1e-6);
    }
}
