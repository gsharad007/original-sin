use sin_cast::SaturatingFrom;

const SCALE: f64 = 10_000_000.0;
const ALTITUDE_SCALE: f64 = 100.0;

/// Where a photo was taken: a latitude and longitude to a ten-millionth of a
/// degree, and the altitude to a centimetre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    latitude: i32,
    longitude: i32,
    altitude: Option<i32>,
}

fn scaled(value: f64, scale: f64) -> i32 {
    i32::saturating_from((value * scale).round())
}

impl Place {
    /// The place at these degrees and metres; none if it is out of range or
    /// at 0, 0, which cameras write when they do not know. An altitude out of
    /// range is dropped.
    #[must_use]
    pub fn try_new(latitude: f64, longitude: f64, altitude: Option<f64>) -> Option<Self> {
        let in_range = latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
        let is_unset = latitude == 0.0 && longitude == 0.0;
        let altitude = altitude.filter(|a| a.is_finite() && a.abs() < 20_000.0);
        (latitude.is_finite() && longitude.is_finite() && in_range && !is_unset).then(|| Self {
            latitude: scaled(latitude, SCALE),
            longitude: scaled(longitude, SCALE),
            altitude: altitude.map(|a| scaled(a, ALTITUDE_SCALE)),
        })
    }

    /// Degrees north of the equator; south is negative.
    #[must_use]
    pub fn latitude(self) -> f64 {
        f64::from(self.latitude) / SCALE
    }

    /// Degrees east of Greenwich; west is negative.
    #[must_use]
    pub fn longitude(self) -> f64 {
        f64::from(self.longitude) / SCALE
    }

    /// Metres above sea level, if known.
    #[must_use]
    pub fn altitude(self) -> Option<f64> {
        self.altitude.map(|a| f64::from(a) / ALTITUDE_SCALE)
    }
}
