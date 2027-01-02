use sin_cast::pixel_count;

use super::optics::{Optics, Warp};
use super::{Crop, Develop, Spot};

/// Where each point of the developed picture comes from on the camera
/// picture: back through the crop, the straightening and the lens and
/// perspective corrections.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    crop: [f64; 4],
    turn: Straighten,
    size: (f64, f64),
    warp: Option<Warp>,
}

impl Mapping {
    /// The camera-picture position, in pixels, under a point of the
    /// developed picture given as fractions.
    #[must_use]
    pub fn source(&self, point: (f64, f64)) -> (f64, f64) {
        let straight = self.straight(point);
        self.warp.map_or(straight, |warp| warp.source(straight))
    }

    /// The position on the corrected picture, before its bend is undone.
    fn straight(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [left, top, right, bottom] = self.crop;
        let x = x.mul_add(right - left, left) * self.size.0;
        let y = y.mul_add(bottom - top, top) * self.size.1;
        self.turn.source(x, y)
    }

    /// The point of the developed picture, as fractions, over a camera
    /// position in pixels. The bend is undone first; cropping and
    /// straightening are both a turn, a stretch and a shift, so three
    /// points of `straight` undo them.
    #[must_use]
    pub fn place(&self, point: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.warp.map_or(point, |warp| warp.place(point));
        let origin = self.straight((0.0, 0.0));
        let across = self.straight((1.0, 0.0));
        let down = self.straight((0.0, 1.0));
        let (ax, ay) = (across.0 - origin.0, across.1 - origin.1);
        let (dx, dy) = (down.0 - origin.0, down.1 - origin.1);
        let (px, py) = (x - origin.0, y - origin.1);
        let det = ax.mul_add(dy, -(ay * dx));
        if det.abs() < f64::EPSILON {
            return (px, py);
        }
        (px.mul_add(dy, -(py * dx)) / det, ax.mul_add(py, -(ay * px)) / det)
    }

    /// Whether the picture is only cropped: neither turned nor bent.
    fn is_plain(&self) -> bool {
        self.turn.is_level() && self.warp.is_none()
    }

    /// How much straightening and the corrections enlarge the picture.
    #[must_use]
    pub fn zoom(&self) -> f64 {
        self.turn.scale * self.warp.map_or(1.0, |warp| warp.zoom())
    }

    /// The crop's edges as fractions: left, top, right, bottom.
    #[must_use]
    pub const fn crop(&self) -> [f64; 4] {
        self.crop
    }
}

/// Turning a picture about its centre, enlarged just enough that no empty
/// corner shows, as Picasa and Lightroom straighten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straighten {
    cos: f64,
    sin: f64,
    scale: f64,
    centre: (f64, f64),
}

impl Straighten {
    /// A turn of `degrees` clockwise of a picture of `width` by `height`.
    #[must_use]
    pub fn new(degrees: f64, width: f64, height: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let long = width.max(height) / width.min(height).max(1.0);
        let scale = long.mul_add(sin.abs(), cos.abs());
        Self { cos, sin, scale, centre: (width / 2.0, height / 2.0) }
    }

    /// Whether the turn is none.
    #[must_use]
    pub fn is_level(&self) -> bool {
        self.sin.abs() < 1e-9
    }

    /// The camera-picture pixel shown at output pixel (x, y).
    #[must_use]
    pub fn source(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = ((x - self.centre.0) / self.scale, (y - self.centre.1) / self.scale);
        let sx = self.cos.mul_add(dx, self.sin * dy);
        let sy = (-self.sin).mul_add(dx, self.cos * dy);
        (sx + self.centre.0, sy + self.centre.1)
    }
}

impl Develop {
    /// The straightening in degrees, clockwise.
    #[must_use]
    pub fn tilt_degrees(&self) -> f64 {
        f64::from(self.straighten) / 10.0
    }

    /// Whether the other recipe leaves every point of the photo where this
    /// one does.
    #[must_use]
    pub fn is_shaped_as(&self, other: &Self) -> bool {
        let bends = |optics: &Optics| (optics.distortion, optics.vertical, optics.horizontal);
        (self.crop, self.straighten) == (other.crop, other.straighten)
            && bends(&self.optics) == bends(&other.optics)
            && self.optics.profile == other.optics.profile
    }

    /// Size of the developed picture for a camera picture of `width` by
    /// `height`: the crop is all that changes it.
    #[must_use]
    pub fn shape(&self, width: f64, height: f64) -> (f64, f64) {
        self.crop.map_or((width, height), |c| (width * c.width(), height * c.height()))
    }

    /// The corner and the size of the pixels left of a camera picture of
    /// this size, when all that is done to its shape is a crop. No pixel is
    /// then blended with its neighbours.
    #[must_use]
    pub fn cropped(&self, camera: (u32, u32)) -> Option<((u32, u32), (u32, u32))> {
        let (width, height) = (f64::from(camera.0), f64::from(camera.1));
        let mapping = self.mapping(width, height);
        if !mapping.is_plain() || self.optics.reads_apart() {
            return None;
        }
        let ([left, top, ..], shape) = (mapping.crop(), self.shape(width, height));
        let edge = |at: f64, size: u32| (pixel_count(at + 1.0) - 1).min(size);
        let corner = (edge(left * width, camera.0), edge(top * height, camera.1));
        let least = |side: f64, most: u32| pixel_count(side).min(most);
        Some((corner, (least(shape.0, camera.0 - corner.0), least(shape.1, camera.1 - corner.1))))
    }

    /// Where a point of the developed picture (fractions, before the user's
    /// quarter turns) lies on the camera picture of `width` by `height`.
    #[must_use]
    pub fn source_point(&self, point: (f64, f64), (width, height): (f64, f64)) -> (f64, f64) {
        let (x, y) = self.mapping(width, height).source(point);
        (x / width, y / height)
    }

    /// Where a point of the camera picture of `width` by `height`, given as
    /// fractions, lies on the developed picture: the way back from
    /// [`Self::source_point`]. Points cropped away fall outside 0 to 1.
    #[must_use]
    pub fn place_point(&self, (x, y): (f64, f64), (width, height): (f64, f64)) -> (f64, f64) {
        self.mapping(width, height).place((x * width, y * height))
    }

    /// How big the camera picture is, in proportion, for a developed
    /// picture of `width` by `height`.
    #[must_use]
    pub fn camera_shape(&self, width: f64, height: f64) -> (f64, f64) {
        self.crop.map_or((width, height), |c| (width / c.width(), height / c.height()))
    }

    /// How the developed picture's points are found on a camera picture of
    /// `width` by `height`.
    pub fn mapping(&self, width: f64, height: f64) -> Mapping {
        Mapping {
            crop: self.crop.map_or([0.0, 0.0, 1.0, 1.0], Crop::edges),
            turn: Straighten::new(self.tilt_degrees(), width, height),
            size: (width, height),
            warp: self.optics.warp(width, height),
        }
    }

    /// Where a circle on the camera picture, its centre and radius as
    /// fractions as a [`Spot`] holds them, falls on a developed picture of
    /// `width` by `height` pixels: centre and radius in pixels.
    #[must_use]
    pub fn placed_circle(&self, spot: Spot, (width, height): (f64, f64)) -> [f64; 3] {
        let camera = self.camera_shape(width, height);
        let [x, y, radius] = spot.parts();
        let (px, py) = self.place_point((x, y), camera);
        let zoom = self.mapping(camera.0, camera.1).zoom();
        [px * width, py * height, radius * camera.0.min(camera.1) * zoom]
    }
}
