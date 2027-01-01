//! Where a photo's pixels fall on the cylinder a panorama is drawn on.
//!
//! The camera turns about itself between photos, so seen from there all
//! of them lie on one cylinder around it, and turning the camera only
//! slides a photo along it. A pixel's place on the cylinder is its
//! direction: the angle across times the focal length, and its height at
//! that distance.

use std::f64::consts::FRAC_PI_2;

use exif::{Exif, In, Tag, Value};

/// The diagonal of a 35 mm film frame, in millimetres.
const FULL_FRAME: f64 = 43.266_615;
/// The focal length assumed for a photo that does not say, in 35 mm
/// terms: a phone's main camera, or a compact's widest.
pub(super) const ASSUMED: f64 = 28.0;
/// The widest angle from the middle a pixel is taken at.
const WIDEST: f64 = FRAC_PI_2 * 0.98;
/// Points along each side of a photo's outline.
const STEPS: u32 = 16;

/// The focal length a photo was taken at, in 35 mm terms: as its EXIF
/// says, or worked out from the focal length and the size of the sensor,
/// which cameras such as Canon's give by its pixels to the inch or
/// centimetre. `size` is the photo's size in pixels.
pub(super) fn full_frame(bytes: &[u8], size: (u32, u32)) -> Option<f64> {
    let exif = sin_engine::exif_in(bytes)?;
    let said = number(&exif, Tag::FocalLengthIn35mmFilm).filter(|focal| *focal > 0.0);
    said.or_else(|| {
        let focal = number(&exif, Tag::FocalLength).filter(|focal| *focal > 0.0)?;
        let unit =
            match exif.get_field(Tag::FocalPlaneResolutionUnit, In::PRIMARY)?.value.get_uint(0)? {
                2 => 25.4,
                3 => 10.0,
                4 => 1.0,
                _ => return None,
            };
        let across = number(&exif, Tag::FocalPlaneXResolution)?;
        let down = number(&exif, Tag::FocalPlaneYResolution).unwrap_or(across);
        let resolution = f64::midpoint(across, down) / unit;
        let sensor = f64::from(size.0).hypot(f64::from(size.1)) / resolution;
        let crop = FULL_FRAME / sensor;
        (0.5..=8.0).contains(&crop).then_some(focal * crop)
    })
}

/// A number the EXIF gives.
fn number(exif: &Exif, tag: Tag) -> Option<f64> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(values) => values.first().map(exif::Rational::to_f64),
        Value::Short(values) => values.first().map(|value| f64::from(*value)),
        Value::Long(values) => values.first().map(|value| f64::from(*value)),
        _ => None,
    }
    .filter(|value| value.is_finite())
}

/// A photo's size and focal length, in its own pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lens {
    focal: f64,
    width: f64,
    height: f64,
}

/// Where a line down the cylinder falls on the photo: how far across, and
/// by how much it is drawn out.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    x: f64,
    cos: f64,
}

impl Lens {
    /// The lens of a photo this size, its focal length given in 35 mm terms.
    pub(super) fn new((width, height): (u32, u32), full_frame: Option<f64>) -> Self {
        let full_frame = full_frame.filter(|focal| (4.0..=2000.0).contains(focal));
        let (width, height) = (f64::from(width), f64::from(height));
        let focal = full_frame.unwrap_or(ASSUMED) / FULL_FRAME * width.hypot(height);
        Self { focal, width, height }
    }

    fn middle(self) -> (f64, f64) {
        ((self.width - 1.0) / 2.0, (self.height - 1.0) / 2.0)
    }

    /// Where the pixel at `(x, y)` falls on the cylinder, from the photo's
    /// middle.
    pub(super) fn onto(self, (x, y): (f64, f64)) -> (f64, f64) {
        let (across, down) = (x - self.middle().0, y - self.middle().1);
        (self.focal * (across / self.focal).atan(), self.focal * down / across.hypot(self.focal))
    }

    /// The pixel that falls at `(u, v)` on the cylinder, within the photo
    /// or not.
    pub(super) fn back(self, (u, v): (f64, f64)) -> (f64, f64) {
        self.on(self.column(u), v)
    }

    /// The line of the cylinder at `u` across it.
    pub(super) fn column(self, u: f64) -> Column {
        let angle = (u / self.focal).clamp(-WIDEST, WIDEST);
        Column { x: self.focal.mul_add(angle.tan(), self.middle().0), cos: angle.cos() }
    }

    /// The pixel that falls at `v` down a line of the cylinder.
    pub(super) fn on(self, column: Column, v: f64) -> (f64, f64) {
        (column.x, v / column.cos + self.middle().1)
    }

    /// Whether the photo holds a pixel at `(x, y)`.
    pub(super) fn holds(self, (x, y): (f64, f64)) -> bool {
        (-0.5..self.width - 0.5).contains(&x) && (-0.5..self.height - 0.5).contains(&y)
    }

    /// How far the photo reaches across and down on the cylinder from its
    /// middle, through its middle.
    pub(super) fn reach(self) -> (f64, f64) {
        (self.focal * (self.width / 2.0 / self.focal).atan(), self.height / 2.0)
    }

    /// Points around the photo's edge, on the cylinder.
    pub(super) fn outline(self) -> Vec<(f64, f64)> {
        let (right, bottom) = (self.width - 1.0, self.height - 1.0);
        let along = |step: u32| f64::from(step) / f64::from(STEPS);
        (0..=STEPS)
            .flat_map(|step| {
                let (x, y) = (along(step) * right, along(step) * bottom);
                [(x, 0.0), (x, bottom), (0.0, y), (right, y)]
            })
            .map(|pixel| self.onto(pixel))
            .collect()
    }

    pub(super) const fn size(self) -> (f64, f64) {
        (self.width, self.height)
    }
}
