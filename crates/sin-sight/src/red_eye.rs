//! Red eyes found in a photo, as the red-eye fixes a person would click,
//! so one press fixes them all.
//!
//! The photo is decoded large enough to see the pupils of a group, turned
//! upright as the user turned it so the faces stand up, and searched for
//! faces; each face's red pupils become fixes placed on the camera
//! picture, where fixes live (ADR 0048).

use std::path::Path;

use image::RgbImage;
use image::imageops;
use sin_catalog::develop::Spot;
use sin_faces::{Detector, red_pupils};

use sin_imaging::picture;

/// The longest side the photo is looked at: a pupil in a group photo is
/// still a few pixels across.
const SIDE: u32 = 2048;

/// The fixes for the red eyes in a photo the user turned `turns` quarter
/// turns clockwise.
///
/// # Errors
///
/// Fails when the photo cannot be read or the face model cannot be run.
pub fn find_red_eyes(root: &Path, relative: &Path, turns: u8) -> Result<Vec<Spot>, String> {
    let base = picture::base(root, relative, SIDE).ok_or("The photo could not be read.")?;
    let detector = Detector::new().map_err(|error| error.to_string())?;
    red_eyes(&detector, &base.to_rgb8(), turns)
}

/// The fixes for the red eyes on a camera picture, its faces looked for
/// upright.
///
/// # Errors
///
/// Fails when the face model cannot be run.
pub fn red_eyes(detector: &Detector, camera: &RgbImage, turns: u8) -> Result<Vec<Spot>, String> {
    let upright = turned(camera, turns);
    let faces = detector.find(&upright).map_err(|error| error.to_string())?;
    let (width, height) = (f64::from(camera.width()), f64::from(camera.height()));
    let back = |[x, y]: [f32; 2]| back(f64::from(x), f64::from(y), turns, (width, height));
    let pupils = faces.iter().flat_map(|face| red_pupils(&upright, face));
    let fixes = pupils.filter_map(|pupil| {
        let (x, y) = back(pupil.centre);
        Spot::new(x / width, y / height, f64::from(pupil.radius) / width.min(height))
    });
    Ok(fixes.collect())
}

fn turned(picture: &RgbImage, turns: u8) -> RgbImage {
    match turns % 4 {
        1 => imageops::rotate90(picture),
        2 => imageops::rotate180(picture),
        3 => imageops::rotate270(picture),
        _ => picture.clone(),
    }
}

/// Where a point on the upright picture lies on the camera picture of
/// `width` by `height`.
fn back(x: f64, y: f64, turns: u8, (width, height): (f64, f64)) -> (f64, f64) {
    match turns % 4 {
        1 => (y, height - x),
        2 => (width - x, height - y),
        3 => (width - y, x),
        _ => (x, y),
    }
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;
    use crate::testing::test_photo;
    use sin_cast::SaturatingFrom;

    /// The portrait with its pupils painted red, and where they are, or
    /// `None` without the test photos.
    fn red_portrait(detector: &Detector) -> Option<(RgbImage, Vec<[f32; 2]>)> {
        let portrait = test_photo("portrait-a.jpg")?;
        let mut picture = image::load_from_memory(&portrait).expect("photo").to_rgb8();
        let face = detector.find(&picture).expect("ran")[0];
        let eyes = vec![face.marks[0], face.marks[1]];
        for &[x, y] in &eyes {
            let (x, y) = (whole(x), whole(y));
            let spot = (y - 2..=y + 2).flat_map(|py| (x - 2..=x + 2).map(move |px| (px, py)));
            for (px, py) in spot {
                picture.put_pixel(px, py, Rgb([200, 30, 40]));
            }
        }
        Some((picture, eyes))
    }

    fn whole(at: f32) -> u32 {
        u32::saturating_from(at)
    }

    /// The fixes' centres in pixels of a picture `width` by `height`.
    fn centres(fixes: &[Spot], (width, height): (u32, u32)) -> Vec<[f64; 2]> {
        let at = |spot: &Spot| spot.parts();
        fixes
            .iter()
            .map(at)
            .map(|[x, y, _]| [x * f64::from(width), y * f64::from(height)])
            .collect()
    }

    #[test]
    fn red_pupils_become_fixes_on_the_camera_picture_however_it_was_turned() {
        let detector = Detector::new().expect("model");
        let Some((upright, eyes)) = red_portrait(&detector) else { return };
        let size = upright.dimensions();
        for turns in 0..4 {
            let camera = turned(&upright, (4 - turns) % 4);
            let fixes = red_eyes(&detector, &camera, turns).expect("looked");
            assert_eq!(fixes.len(), 2, "turned {turns}");
            let on_camera = centres(&fixes, camera.dimensions());
            let upright_again: Vec<(f64, f64)> = on_camera
                .iter()
                .map(|&[x, y]| {
                    let (width, height) = (f64::from(camera.width()), f64::from(camera.height()));
                    forward(x, y, turns, (width, height))
                })
                .collect();
            for ((x, y), eye) in upright_again.iter().zip(&eyes) {
                let off = (x - f64::from(eye[0])).hypot(y - f64::from(eye[1]));
                assert!(off < 2.0, "turned {turns}: {off} pixels off in {size:?}");
            }
        }
    }

    /// Where a point on the camera picture lies once turned upright.
    fn forward(x: f64, y: f64, turns: u8, (width, height): (f64, f64)) -> (f64, f64) {
        match turns % 4 {
            1 => (height - y, x),
            2 => (width - x, height - y),
            3 => (y, width - x),
            _ => (x, y),
        }
    }

    #[test]
    fn a_photo_without_red_eyes_or_faces_needs_no_fixes_and_a_missing_one_says_so() {
        let root = tempfile::tempdir().expect("root");
        let missing = find_red_eyes(root.path(), Path::new("gone.jpg"), 0);
        assert_eq!(missing, Err("The photo could not be read.".to_owned()));
        let detector = Detector::new().expect("model");
        let blank = RgbImage::from_pixel(64, 48, Rgb([200, 30, 40]));
        assert_eq!(red_eyes(&detector, &blank, 1), Ok(vec![]));
        let Some(portrait) = test_photo("portrait-a.jpg") else { return };
        std::fs::write(root.path().join("a.jpg"), portrait).expect("photo");
        assert_eq!(find_red_eyes(root.path(), Path::new("a.jpg"), 0), Ok(vec![]));
    }
}
