//! Red pupils, where a flash lit the back of the eye, found from the
//! pixels round each eye of a face.
//!
//! A flash close beside the lens lights the blood at the back of the eye,
//! and a pupil opened wide in the dark shows it as a round red disc. Round
//! each eye the detector marks, pixels far redder than they are green or
//! blue are gathered into patches, and the patch nearest the mark is the
//! pupil if it is about the size and shape of one. Skin is redder than it
//! is green, but by far less; lips, a red jumper or a red-lit room are too
//! big, too far from the eye or everywhere.

use image::RgbImage;

use crate::Found;
use sin_cast::{NearestFrom, SaturatingFrom};

/// A red pupil: its centre and the radius of a circle that covers it, in
/// pixels of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pupil {
    /// The middle of the pupil, across and down.
    pub centre: [f32; 2],
    /// How far from the centre the circle reaches.
    pub radius: f32,
}

/// How far round each eye mark to look, as a share of the distance
/// between the eyes: the marks can be off by a fifth of an eye's width.
const REACH: f32 = 0.2;
/// A pixel is red when its red is at least this many times its green and
/// its blue, and more than either by at least [`MORE_RED`] of 255. Skin in
/// flash light comes to about one and a half times; red pupils to two and
/// far more. The dark red-brown shadow by the lashes in warm light can be
/// twice as red as it is green, but by about 50 levels, not 60.
const REDDER: f32 = 1.8;
const MORE_RED: f32 = 60.0;
/// The widest a pupil is, as a share of the distance between the eyes: a
/// pupil wide open is about 8 mm across, the eyes about 63 mm apart.
const WIDEST: f32 = 0.2;
/// The least share of its bounding box a round patch fills; a disc fills
/// more than three quarters.
const ROUND: f32 = 0.45;
/// The longest side of a patch's box at most this many times its shortest.
const LONGEST: f32 = 2.0;
/// Patches of fewer pixels are noise.
const FEWEST: usize = 3;
/// Above this share of red pixels round the eye, the light is red, not
/// the pupil.
const MOST_RED: f32 = 0.5;
/// Eyes nearer than this in the picture are too small to look into.
const SMALLEST_SPAN: f32 = 16.0;
/// How much wider than the pupil the fix's circle is: the fix fades out
/// over the outer part of it, and the pupil's rim is only partly red.
const MARGIN: f32 = 1.4;

/// The red pupils of a face, none if its eyes are too small to tell.
#[must_use]
pub fn red_pupils(picture: &RgbImage, face: &Found) -> Vec<Pupil> {
    let [right, left] = [face.marks[0], face.marks[1]];
    let span = (left[0] - right[0]).hypot(left[1] - right[1]);
    if span < SMALLEST_SPAN {
        return Vec::new();
    }
    [right, left].into_iter().filter_map(|eye| pupil(picture, eye, span)).collect()
}

/// The pixels round one eye, as whether each is red, row by row.
struct Window {
    left: u32,
    top: u32,
    width: usize,
    red: Vec<bool>,
}

impl Window {
    fn round(picture: &RgbImage, [x, y]: [f32; 2], reach: f32) -> Option<Self> {
        let (left, right) = (pixel(x - reach, picture.width()), pixel(x + reach, picture.width()));
        let (top, bottom) =
            (pixel(y - reach, picture.height()), pixel(y + reach, picture.height()));
        (right > left && bottom > top).then(|| Self {
            left,
            top,
            width: usize::try_from(right - left).unwrap_or(0),
            red: (top..bottom)
                .flat_map(|py| (left..right).map(move |px| (px, py)))
                .map(|(px, py)| is_red(picture.get_pixel(px, py).0))
                .collect(),
        })
    }

    /// Each patch of red pixels touching side by side or above and below.
    fn patches(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.red.len()];
        let mut patches = Vec::new();
        for (start, &red) in self.red.iter().enumerate() {
            let fresh = seen.get_mut(start).is_some_and(|seen| !std::mem::replace(seen, true));
            if red && fresh {
                patches.push(self.patch_from(start, &mut seen));
            }
        }
        patches
    }

    /// The red pixels joined to `start`, each marked in `seen`.
    fn patch_from(&self, start: usize, seen: &mut [bool]) -> Vec<usize> {
        let (mut patch, mut waiting) = (Vec::new(), vec![start]);
        while let Some(at) = waiting.pop() {
            patch.push(at);
            let fresh = self
                .beside(at)
                .filter(|&next| self.red.get(next) == Some(&true))
                .filter(|&next| seen.get_mut(next).is_some_and(|s| !std::mem::replace(s, true)));
            waiting.extend(fresh);
        }
        patch
    }

    fn beside(&self, at: usize) -> impl Iterator<Item = usize> + use<> {
        let (width, length) = (self.width, self.red.len());
        let column = at % width;
        let left = (column > 0).then(|| at - 1);
        let right = (column + 1 < width).then_some(at + 1);
        let up = at.checked_sub(width);
        let down = Some(at + width).filter(|&below| below < length);
        [left, right, up, down].into_iter().flatten()
    }
}

/// A patch's pixel count, middle and bounding box size, in the window.
struct Shape {
    count: usize,
    middle: [f32; 2],
    size: [f32; 2],
}

impl Shape {
    fn of(patch: &[usize], width: usize) -> Self {
        let places = patch.iter().map(|&at| [at % width, at / width]);
        let (mut low, mut high, mut sum) = ([usize::MAX; 2], [0; 2], [0.0; 2]);
        for [x, y] in places {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
            sum = [sum[0] + small(x), sum[1] + small(y)];
        }
        let count = patch.len();
        Self {
            count,
            middle: sum.map(|total| total / small(count) + 0.5),
            size: [small(high[0] - low[0] + 1), small(high[1] - low[1] + 1)],
        }
    }

    /// Whether the patch is about the size and shape of a pupil.
    fn is_pupil(&self, span: f32) -> bool {
        let [wide, high] = self.size;
        let (longest, shortest) = (wide.max(high), wide.min(high));
        self.count >= FEWEST
            && longest <= WIDEST.mul_add(span, 1.0)
            && longest <= LONGEST * shortest
            && small(self.count) >= ROUND * wide * high
    }
}

fn pupil(picture: &RgbImage, eye: [f32; 2], span: f32) -> Option<Pupil> {
    let window = Window::round(picture, eye, REACH * span)?;
    let reds = window.red.iter().filter(|&&red| red).count();
    if small(reds) > MOST_RED * small(window.red.len()) {
        return None;
    }
    let origin =
        [small(usize::saturating_from(window.left)), small(usize::saturating_from(window.top))];
    let found = window.patches().into_iter().map(|patch| Shape::of(&patch, window.width));
    let centre = |shape: &Shape| [origin[0] + shape.middle[0], origin[1] + shape.middle[1]];
    let away = |shape: &Shape| {
        let [x, y] = centre(shape);
        (x - eye[0]).hypot(y - eye[1])
    };
    let nearest =
        found.filter(|shape| shape.is_pupil(span)).min_by(|a, b| away(a).total_cmp(&away(b)))?;
    let radius = MARGIN * nearest.size[0].max(nearest.size[1]) / 2.0;
    Some(Pupil { centre: centre(&nearest), radius })
}

fn is_red([red, green, blue]: [u8; 3]) -> bool {
    let [red, green, blue] = [red, green, blue].map(f32::from);
    let most = green.max(blue);
    red >= REDDER * most && red - most >= MORE_RED
}

/// The whole pixel at `at`, kept inside a picture `limit` pixels across.
fn pixel(at: f32, limit: u32) -> u32 {
    u32::saturating_from(at.max(0.0)).min(limit)
}

fn small(value: usize) -> f32 {
    f32::nearest_from(value)
}

#[cfg(test)]
mod tests;
