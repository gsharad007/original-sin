//! Finding faces with YuNet, a small detector (MIT licence) that ships with
//! the app, so finding faces needs no download.

use image::RgbImage;
use image::imageops::{self, FilterType};
use tract_onnx::prelude::*;

use crate::{Error, Plan, plan};
use sin_cast::{NearestFrom, SaturatingFrom};

const MODEL: &[u8] = include_bytes!("../models/face_detection_yunet_2023mar.onnx");
/// The model looks at a square this many pixels across.
const SIDE: u32 = 640;
const STRIDES: [usize; 3] = [8, 16, 32];
/// How sure the detector must be: YuNet's own default.
pub const MIN_SCORE: f32 = 0.9;
/// Boxes overlapping more than this are the same face.
const OVERLAP: f32 = 0.3;

/// A face in a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// Left, top, width and height, in pixels of the picture searched.
    pub rect: [f32; 4],
    /// The eyes (the person's right, then left), the tip of the nose and
    /// the corners of the mouth (right, then left), in pixels.
    pub marks: [[f32; 2]; 5],
    /// How sure the detector is, 0 to 1.
    pub score: f32,
}

impl Found {
    fn scaled(self, by: f32) -> Self {
        Self {
            rect: self.rect.map(|value| value * by),
            marks: self.marks.map(|[x, y]| [x * by, y * by]),
            score: self.score,
        }
    }

    fn overlap(&self, other: &Self) -> f32 {
        let [ax, ay, aw, ah] = self.rect;
        let [bx, by, bw, bh] = other.rect;
        let across = ((ax + aw).min(bx + bw) - ax.max(bx)).max(0.0);
        let down = ((ay + ah).min(by + bh) - ay.max(by)).max(0.0);
        let shared = across * down;
        let union = aw.mul_add(ah, bw * bh) - shared;
        if union > 0.0 { shared / union } else { 0.0 }
    }
}

/// The face detector, ready to run.
pub struct Detector {
    plan: Plan,
}

impl Detector {
    /// The detector from the model file's bytes.
    ///
    /// # Errors
    ///
    /// Fails when the model cannot be read.
    pub fn new() -> Result<Self, Error> {
        Ok(Self { plan: plan(MODEL)? })
    }

    /// Every face in the picture, surest first.
    ///
    /// # Errors
    ///
    /// Fails when the model cannot be run on the picture.
    pub fn find(&self, picture: &RgbImage) -> Result<Vec<Found>, Error> {
        let longest = picture.width().max(picture.height()).max(1);
        let scale = side() / pixels(longest);
        let small = imageops::resize(
            picture,
            fitted(picture.width(), scale),
            fitted(picture.height(), scale),
            FilterType::Triangle,
        );
        let outputs = self.plan.run(tvec!(blob(&small)?.into()))?;
        let mut views = Vec::with_capacity(outputs.len());
        for output in &outputs {
            views.push(output.try_as_plain_ram()?.as_slice::<f32>()?);
        }
        let found = candidates(&views)?;
        Ok(kept(found).into_iter().map(|face| face.scaled(1.0 / scale)).collect())
    }
}

fn pixels(count: u32) -> f32 {
    f32::nearest_from(count)
}

fn side() -> f32 {
    pixels(SIDE)
}

fn fitted(length: u32, scale: f32) -> u32 {
    u32::saturating_from((pixels(length) * scale).round().clamp(1.0, side()))
}

/// The picture as the model wants it: blue, green, red planes of 0-255
/// values, padded with black to the model's square.
fn blob(picture: &RgbImage) -> Result<Tensor, Error> {
    let side = usize::saturating_from(SIDE);
    let mut planes = vec![0.0_f32; 3 * side * side];
    for (x, y, pixel) in picture.enumerate_pixels() {
        let at = usize::saturating_from(y) * side + usize::saturating_from(x);
        let [red, green, blue] = pixel.0;
        for (slot, value) in planes.iter_mut().skip(at).step_by(side * side).zip([blue, green, red])
        {
            *slot = f32::from(value);
        }
    }
    Ok(Tensor::from_shape(&[1, 3, side, side], &planes)?)
}

/// Every place the model scored above [`MIN_SCORE`], decoded the way
/// YuNet's authors decode it: scores, boxes and marks per grid cell, for
/// each of three grid sizes.
fn candidates(outputs: &[&[f32]]) -> Result<Vec<Found>, Error> {
    if outputs.len() != 4 * STRIDES.len() {
        return Err(Error(format!("the face model gave {} outputs", outputs.len())));
    }
    let mut found = Vec::new();
    for (level, stride) in STRIDES.into_iter().enumerate() {
        let at =
            |kind: usize| outputs.get(level + kind * STRIDES.len()).copied().unwrap_or_default();
        scan([at(0), at(1), at(2), at(3)], stride, &mut found)?;
    }
    Ok(found)
}

/// The faces in one grid size: its class and object scores, boxes and marks.
fn scan(
    [class, object, boxes, marks]: [&[f32]; 4],
    stride: usize,
    found: &mut Vec<Found>,
) -> Result<(), Error> {
    let cols = usize::saturating_from(SIDE) / stride;
    let cells = cols * cols;
    if [class.len(), object.len(), boxes.len() / 4, marks.len() / 10] != [cells; 4] {
        return Err(Error("the face model's outputs have the wrong size".into()));
    }
    let marks = marks.as_chunks::<2>().0.as_chunks::<5>().0;
    let rows = class.iter().zip(object).zip(boxes.as_chunks::<4>().0).zip(marks);
    for (cell, (((class, object), bounds), marks)) in rows.enumerate() {
        let score = (class.clamp(0.0, 1.0) * object.clamp(0.0, 1.0)).sqrt();
        if score >= MIN_SCORE {
            let place = Cell { col: cell % cols, row: cell / cols, stride };
            found.push(place.face(bounds, marks, score));
        }
    }
    Ok(())
}

struct Cell {
    col: usize,
    row: usize,
    stride: usize,
}

impl Cell {
    fn face(&self, bounds: &[f32; 4], marks: &[[f32; 2]; 5], score: f32) -> Found {
        let (col, row, stride) = (
            f32::nearest_from(self.col),
            f32::nearest_from(self.row),
            f32::nearest_from(self.stride),
        );
        let (cx, cy) = ((col + bounds[0]) * stride, (row + bounds[1]) * stride);
        let (w, h) = (bounds[2].exp() * stride, bounds[3].exp() * stride);
        Found {
            rect: [w.mul_add(-0.5, cx), h.mul_add(-0.5, cy), w, h],
            marks: marks.map(|[x, y]| [(x + col) * stride, (y + row) * stride]),
            score,
        }
    }
}

/// The surest box of each face: lesser boxes over it are dropped.
fn kept(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Found> = Vec::new();
    for face in found {
        if kept.iter().all(|other| other.overlap(&face) <= OVERLAP) {
            kept.push(face);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(name: &str) -> RgbImage {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        image::open(path).expect("fixture").to_rgb8()
    }

    #[test]
    fn one_face_in_a_portrait_with_its_eyes_above_its_mouth() {
        let detector = Detector::new().expect("model");
        let faces = detector.find(&picture("astronaut.jpg")).expect("ran");
        assert_eq!(faces.len(), 1, "{faces:?}");
        let face = faces[0];
        let [x, y, w, h] = face.rect;
        assert!(w > 40.0 && h > 40.0 && x > 0.0 && y > 0.0, "{face:?}");
        let [right_eye, left_eye, nose, right_mouth, _] = face.marks;
        assert!(right_eye[0] < left_eye[0], "the person's right eye is on the picture's left");
        assert!(right_eye[1] < nose[1] && nose[1] < right_mouth[1]);
        assert!(face.score >= MIN_SCORE);
    }

    #[test]
    fn two_people_are_two_faces_and_an_empty_picture_none() {
        let detector = Detector::new().expect("model");
        let mut faces = detector.find(&picture("pair.jpg")).expect("ran");
        assert_eq!(faces.len(), 2, "{faces:?}");
        faces.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        assert!(faces[0].rect[0] + faces[0].rect[2] < faces[1].rect[0], "side by side");
        let blank = RgbImage::from_pixel(300, 200, image::Rgb([128, 128, 128]));
        assert_eq!(detector.find(&blank).expect("ran"), Vec::<Found>::new());
        assert_eq!(detector.find(&RgbImage::new(1, 1)).expect("ran"), Vec::<Found>::new());
    }

    #[test]
    fn overlapping_boxes_keep_the_surest() {
        let face =
            |x: f32, score: f32| Found { rect: [x, 0.0, 10.0, 10.0], marks: [[0.0; 2]; 5], score };
        let kept = kept(vec![face(0.0, 0.91), face(1.0, 0.95), face(50.0, 0.92)]);
        assert_eq!(kept.iter().map(|f| f.score).collect::<Vec<_>>(), [0.95, 0.92]);
        assert!(
            face(0.0, 1.0).overlap(&Found { rect: [0.0; 4], ..face(0.0, 1.0) }).abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn outputs_of_the_wrong_shape_are_errors() {
        assert!(candidates(&[]).is_err());
        let short: Vec<&[f32]> = vec![&[]; 12];
        assert!(candidates(&short).is_err());
    }
}
