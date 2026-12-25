//! Where a photo was taken, as EXIF says it.

use exif::{Field, In, Rational, Tag, Value};
use sin_core::Place;

use sin_cast::SaturatingFrom;

const fn field(tag: Tag, value: Value) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value }
}

/// The EXIF GPS fields that say where `place` is: latitude, longitude
/// and, when known, altitude.
#[must_use]
pub fn place_fields(place: Place) -> Vec<Field> {
    let (latitude, longitude) = (place.latitude(), place.longitude());
    let reference = |tag, text: &str| field(tag, Value::Ascii(vec![text.as_bytes().to_vec()]));
    let base = vec![
        reference(Tag::GPSLatitudeRef, if latitude < 0.0 { "S" } else { "N" }),
        field(Tag::GPSLatitude, degrees(latitude.abs())),
        reference(Tag::GPSLongitudeRef, if longitude < 0.0 { "W" } else { "E" }),
        field(Tag::GPSLongitude, degrees(longitude.abs())),
    ];
    let altitude = place.altitude().into_iter().flat_map(|metres| {
        [
            field(Tag::GPSAltitudeRef, Value::Byte(vec![u8::from(metres < 0.0)])),
            field(Tag::GPSAltitude, Value::Rational(vec![ratio(metres.abs() * 100.0, 100)])),
        ]
    });
    base.into_iter().chain(altitude).collect()
}

fn degrees(absolute: f64) -> Value {
    let whole = absolute.floor();
    let minutes_total = (absolute - whole) * 60.0;
    let minutes = minutes_total.floor();
    let seconds = (minutes_total - minutes) * 60.0;
    Value::Rational(vec![
        Rational { num: u32::saturating_from(whole), denom: 1 },
        Rational { num: u32::saturating_from(minutes), denom: 1 },
        ratio(seconds * 10_000.0, 10_000),
    ])
}

fn ratio(scaled: f64, denom: u32) -> Rational {
    Rational { num: u32::saturating_from(scaled.round()), denom }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the fields say, one a line.
    fn said(latitude: f64, longitude: f64, altitude: Option<f64>) -> Vec<String> {
        let place = Place::try_new(latitude, longitude, altitude).expect("a place");
        let said = |field: Field| format!("{} {}", field.tag, field.display_value());
        place_fields(place).into_iter().map(said).collect()
    }

    #[test]
    fn a_place_is_said_in_degrees_minutes_and_seconds() {
        assert_eq!(
            said(48.8584, -2.2945, Some(-12.5)),
            [
                "GPSLatitudeRef N",
                "GPSLatitude 48 deg 51 min 30.24 sec",
                "GPSLongitudeRef W",
                "GPSLongitude 2 deg 17 min 40.2 sec",
                "GPSAltitudeRef below sea level",
                "GPSAltitude 12.5",
            ]
        );
        let south = said(-0.5, 0.25, None);
        assert_eq!(
            (south.len(), &*south[0], &*south[2]),
            (4, "GPSLatitudeRef S", "GPSLongitudeRef E")
        );
    }
}
