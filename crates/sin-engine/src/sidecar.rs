use serde::Deserialize;
use sin_core::{Place, UtcSecond};

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "photoTakenTime")]
    taken: Option<Stamp>,
    #[serde(rename = "geoData")]
    geo: Option<Geo>,
    #[serde(rename = "geoDataExif")]
    geo_exif: Option<Geo>,
    description: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Stamp {
    timestamp: String,
}

impl Stamp {
    pub(crate) fn second(self) -> Option<UtcSecond> {
        self.timestamp.parse().ok().map(UtcSecond::from_unix)
    }
}

#[derive(Deserialize)]
struct Geo {
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    altitude: Option<f64>,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Sidecar {
    pub taken: Option<UtcSecond>,
    pub place: Option<Place>,
    pub caption: Option<String>,
}

pub(crate) fn parse(json: &str) -> Sidecar {
    let Ok(raw) = serde_json::from_str::<Raw>(json) else { return Sidecar::default() };
    let place = [raw.geo, raw.geo_exif]
        .into_iter()
        .flatten()
        .find_map(|geo| Place::try_new(geo.latitude, geo.longitude, geo.altitude));
    Sidecar {
        taken: raw.taken.and_then(Stamp::second),
        place,
        caption: raw.description.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty()),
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
    fn an_unset_place_falls_back_to_the_exif_copy() {
        let json = r#"{"geoData":{"latitude":0.0,"longitude":0.0},
            "geoDataExif":{"latitude":10.5,"longitude":20.5,"altitude":1.0}}"#;
        let place = parse(json).place.expect("fallback place");
        assert!((place.latitude() - 10.5).abs() < 1e-6);
    }
}
