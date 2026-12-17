use image::RgbImage;

use crate::{Detector, Found};

/// One of the test photos, or `None` when `SIN_TEST_PHOTOS` is not set.
pub(crate) fn picture(name: &str) -> Option<RgbImage> {
    Some(image::open(sin_fixtures::photo(name)?).expect("test photo").to_rgb8())
}

/// The faces the detector finds in the picture.
pub(crate) fn faces(picture: &RgbImage) -> Vec<Found> {
    Detector::new().expect("model").find(picture).expect("ran")
}

/// A face on a flat picture, its eyes `gap` apart.
pub(crate) fn flat_face(gap: f32) -> Found {
    Found {
        rect: [50.0, 50.0, 100.0, 100.0],
        marks: [[80.0, 90.0], [80.0 + gap, 90.0], [100.0, 110.0], [85.0, 130.0], [115.0, 130.0]],
        score: 0.95,
    }
}
