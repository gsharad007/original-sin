const SCALE: f64 = 10_000_000.0;
const ALTITUDE_SCALE: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    latitude: i32,
    longitude: i32,
    altitude: Option<i32>,
}

#[expect(clippy::cast_possible_truncation, reason = "inputs are range checked before scaling")]
fn scaled(value: f64, scale: f64) -> i32 {
    (value * scale).round() as i32
}

impl Place {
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

    #[must_use]
    pub fn latitude(self) -> f64 {
        f64::from(self.latitude) / SCALE
    }

    #[must_use]
    pub fn longitude(self) -> f64 {
        f64::from(self.longitude) / SCALE
    }

    #[must_use]
    pub fn altitude(self) -> Option<f64> {
        self.altitude.map(|a| f64::from(a) / ALTITUDE_SCALE)
    }
}
