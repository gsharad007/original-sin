//! How a camera was set, as a scan keeps it.

use serde::{Deserialize, Serialize};
use sin_core::Shot;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct ShotRecord {
    lens: Option<String>,
    iso: Option<u32>,
    aperture: Option<f64>,
    exposure: Option<f64>,
    focal: Option<f64>,
    turned: bool,
}

impl ShotRecord {
    pub(super) fn of(shot: &Shot) -> Self {
        let Shot { lens, iso, aperture, exposure, focal, turned } = shot.clone();
        Self { lens, iso, aperture, exposure, focal, turned }
    }

    pub(super) fn shot(&self) -> Shot {
        let Self { lens, iso, aperture, exposure, focal, turned } = self.clone();
        Shot { lens, iso, aperture, exposure, focal, turned }
    }
}
