//! The JPEG a camera puts inside a raw file, which its colours are fitted
//! to.

use image::metadata::Orientation;
use image::{RgbImage, imageops};

/// The camera's own JPEG from inside a raw file, as it lies on the sensor
/// (not turned upright), in sRGB.
#[derive(Clone, Debug)]
pub struct Look {
    /// The JPEG, or a smaller copy of it: a few hundred pixels across is
    /// plenty.
    pub picture: RgbImage,
    /// The JPEG's own size, which tells how much of the sensor it shows.
    pub size: (u32, u32),
}

impl Look {
    /// The JPEG as it lies on a sensor of this size: a few cameras turn it
    /// upright themselves, and it is turned back.
    pub(super) fn laid(self, sensor: (usize, usize), orientation: Option<Orientation>) -> Self {
        if (sensor.0 > sensor.1) == (self.size.0 > self.size.1) {
            return self;
        }
        match orientation {
            Some(Orientation::Rotate90) => self.turned(imageops::rotate270),
            Some(Orientation::Rotate270) => self.turned(imageops::rotate90),
            _ => self,
        }
    }

    fn turned(self, turn: fn(&RgbImage) -> RgbImage) -> Self {
        Self { picture: turn(&self.picture), size: (self.size.1, self.size.0) }
    }
}

#[cfg(test)]
mod tests;
