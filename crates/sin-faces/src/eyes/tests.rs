use image::Rgb;

use super::*;
use crate::testing::{faces, flat_face, picture};
use sin_cast::{NearestFrom, SaturatingFrom};

/// The picture with each face's eyes painted shut: skin from the cheek
/// over the eye, and a thin dark curve of lashes along it.
fn shut(mut picture: RgbImage, faces: &[Found]) -> RgbImage {
    for face in faces {
        let [right, left] = [face.marks[0], face.marks[1]];
        let span = (left[0] - right[0]).hypot(left[1] - right[1]);
        for [x, y] in [right, left] {
            let skin = *picture.get_pixel(pixel(x), pixel(span.mul_add(0.3, y)));
            paint(&mut picture, [x, y], span, skin);
        }
    }
    picture
}

fn paint(picture: &mut RgbImage, [x, y]: [f32; 2], span: f32, skin: Rgb<u8>) {
    let (wide, high) = (span * 0.3, span * 0.2);
    for py in pixel(y - high)..=pixel(y + high) {
        for px in pixel(x - wide)..=pixel(x + wide) {
            let across = (whole_pixel(px) - x) / wide;
            let lashes = across.mul_add(-across, 1.0).mul_add(span * 0.04, y);
            let lash = (whole_pixel(py) - lashes).abs() < span * 0.015;
            picture.put_pixel(px, py, if lash { Rgb([40, 30, 30]) } else { skin });
        }
    }
}

fn pixel(at: f32) -> u32 {
    u32::saturating_from(at)
}

fn whole_pixel(at: u32) -> f32 {
    f32::nearest_from(at)
}

#[test]
fn open_eyes_in_portraits_look_open() {
    for name in ["astronaut.jpg", "portrait-a.jpg", "portrait-b.jpg", "pair.jpg"] {
        let Some(picture) = picture(name) else { return };
        let found = faces(&picture);
        assert!(!found.is_empty(), "{name}");
        for face in &found {
            assert_eq!(eyes_open(&picture, face), Some(true), "{name}");
        }
    }
}

#[test]
fn eyes_painted_shut_look_shut() {
    for name in ["astronaut.jpg", "portrait-a.jpg", "portrait-b.jpg", "pair.jpg"] {
        let Some(picture) = picture(name) else { return };
        let found = faces(&picture);
        let shut = shut(picture, &found);
        for face in &found {
            assert_eq!(eyes_open(&shut, face), Some(false), "{name}");
        }
    }
}

#[test]
fn one_eye_shut_is_a_wink_not_a_blink() {
    let Some(picture) = picture("astronaut.jpg") else { return };
    let face = faces(&picture)[0];
    let mut winking = picture.clone();
    let [right, left] = [face.marks[0], face.marks[1]];
    let span = (left[0] - right[0]).hypot(left[1] - right[1]);
    let skin = *picture.get_pixel(pixel(right[0]), pixel(span.mul_add(0.3, right[1])));
    paint(&mut winking, right, span, skin);
    assert_eq!(eyes_open(&winking, &face), Some(true));
}

#[test]
fn small_or_flat_faces_cannot_be_told() {
    let flat = RgbImage::from_pixel(200, 200, Rgb([150, 120, 100]));
    assert_eq!(eyes_open(&flat, &flat_face(10.0)), None, "too small");
    assert_eq!(eyes_open(&flat, &flat_face(40.0)), None, "nothing to see");
}
