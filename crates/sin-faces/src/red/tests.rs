use image::Rgb;

use super::*;
use crate::testing::{faces, flat_face, picture};
use sin_cast::SaturatingFrom;

const PORTRAITS: [&str; 4] = ["astronaut.jpg", "portrait-a.jpg", "portrait-b.jpg", "pair.jpg"];

fn span(face: &Found) -> f32 {
    face.eyes(0.0).map_or(0.0, |(_, span)| span)
}

/// Paints a red pupil of `radius` at `[x, y]`, with the flash's white
/// glint in it, as a flash photo shows.
fn paint(picture: &mut RgbImage, [x, y]: [f32; 2], radius: f32) {
    let glint = [radius.mul_add(-0.3, x), radius.mul_add(-0.3, y)];
    for py in pixel(y - radius, picture.height())..=pixel(y + radius, picture.height()) {
        for px in pixel(x - radius, picture.width())..=pixel(x + radius, picture.width()) {
            let (cx, cy) =
                (small(usize::saturating_from(px)) + 0.5, small(usize::saturating_from(py)) + 0.5);
            if (cx - glint[0]).hypot(cy - glint[1]) < radius * 0.25 {
                picture.put_pixel(px, py, Rgb([250, 245, 240]));
            } else if (cx - x).hypot(cy - y) < radius {
                picture.put_pixel(px, py, Rgb([190, 35, 40]));
            }
        }
    }
}

#[test]
fn eyes_in_portraits_taken_without_red_eye_have_no_red_pupils() {
    for name in PORTRAITS {
        let Some(picture) = picture(name) else { return };
        for face in &faces(&picture) {
            assert_eq!(red_pupils(&picture, face), [], "{name}");
        }
    }
}

#[test]
fn red_pupils_painted_on_portraits_are_found_and_covered() {
    for name in PORTRAITS {
        let Some(mut red) = picture(name) else { return };
        let found = faces(&red);
        for face in &found {
            for eye in &face.marks[..2] {
                paint(&mut red, *eye, span(face) * 0.05);
            }
        }
        for face in &found {
            let pupils = red_pupils(&red, face);
            assert_eq!(pupils.len(), 2, "{name}");
            for (pupil, eye) in pupils.iter().zip(&face.marks) {
                let off = (pupil.centre[0] - eye[0]).hypot(pupil.centre[1] - eye[1]);
                assert!(off < span(face) * 0.03, "{name}: {off} from the middle");
                let painted = span(face) * 0.05;
                assert!((painted..=painted * 2.0).contains(&pupil.radius), "{name}: {pupil:?}");
            }
        }
    }
}

#[test]
fn a_red_pupil_beside_where_the_eye_was_marked_is_found_there() {
    let Some(mut red) = picture("portrait-a.jpg") else { return };
    let face = faces(&red)[0];
    let shifted = [span(&face).mul_add(0.08, face.marks[0][0]), face.marks[0][1]];
    paint(&mut red, shifted, span(&face) * 0.06);
    let pupils = red_pupils(&red, &face);
    assert_eq!(pupils.len(), 1, "the other eye is not red");
    let off = (pupils[0].centre[0] - shifted[0]).hypot(pupils[0].centre[1] - shifted[1]);
    assert!(off < span(&face) * 0.03, "{off}");
}

#[test]
fn red_light_big_red_things_red_lines_and_small_faces_are_no_pupils() {
    let skin = RgbImage::from_pixel(200, 200, Rgb([200, 140, 115]));
    let face = flat_face(40.0);
    assert_eq!(red_pupils(&skin, &face), [], "flash-lit skin is not red enough");
    let lit = RgbImage::from_pixel(200, 200, Rgb([180, 40, 50]));
    assert_eq!(red_pupils(&lit, &face), [], "red light everywhere");
    let mut scarf = skin.clone();
    paint(&mut scarf, [80.0, 90.0], 7.0);
    assert_eq!(red_pupils(&scarf, &face), [], "wider than a pupil");
    let mut rim = skin.clone();
    for px in 74..87 {
        rim.put_pixel(px, 92, Rgb([190, 35, 40]));
    }
    assert_eq!(red_pupils(&rim, &face), [], "a red eyelid is a line");
    let mut tiny = skin;
    paint(&mut tiny, [80.0, 90.0], 2.0);
    assert_eq!(red_pupils(&tiny, &flat_face(40.0)).len(), 1, "a pupil this size is one");
    assert_eq!(red_pupils(&tiny, &flat_face(10.0)), [], "eyes too small to look into");
}
