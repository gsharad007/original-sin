//! Corrections for the lens and for a camera tilted up or turned aside:
//! the picture is bent so that straight lines come out straight and
//! parallel ones parallel, and enlarged just enough that no empty edge
//! shows. The lens's dark corners and coloured fringes are put right as
//! the picture is read. A lens's measured profile, when one is chosen,
//! is undone nearest the camera picture, beneath the user's own
//! corrections.

use super::profile::{Fitted, Profile};

/// Each correction from -100 to 100, nought leaving the picture be.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Optics {
    /// Barrel distortion straightened above nought, pincushion below.
    pub distortion: i8,
    /// Lines that lean in towards the top, as when the camera was tilted
    /// up, made upright above nought; leaning out, below.
    pub vertical: i8,
    /// Lines that lean in towards the right made level above nought.
    pub horizontal: i8,
    /// Dark corners lightened above nought, darkened below.
    pub vignetting: i8,
    /// Red drawn in towards the middle above nought, out below, to close
    /// red and cyan fringes at the edges.
    pub red_fringe: i8,
    /// Blue likewise, for blue and yellow fringes.
    pub blue_fringe: i8,
    /// The lens's own measured faults, worked out for this photo. Boxed,
    /// since few photos have one and every recipe carries the room.
    pub profile: Option<Box<Profile>>,
}

/// One correction set on every chosen photo alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Optic {
    /// Sets the distortion correction.
    Distortion(i8),
    /// Sets the upright correction.
    Vertical(i8),
    /// Sets the level correction.
    Horizontal(i8),
    /// Sets the vignetting correction.
    Vignetting(i8),
    /// Sets the red fringe correction.
    RedFringe(i8),
    /// Sets the blue fringe correction.
    BlueFringe(i8),
    /// A lens profile worked out for the photo, or none.
    Profile(Option<Box<Profile>>),
}

impl Optic {
    /// Makes the change to `optics`, keeping each value from -100 to 100.
    pub fn apply(&self, optics: &mut Optics) {
        let (slot, value) = match *self {
            Self::Profile(ref profile) => {
                optics.profile.clone_from(profile);
                return;
            }
            Self::Distortion(v) => (&mut optics.distortion, v),
            Self::Vertical(v) => (&mut optics.vertical, v),
            Self::Horizontal(v) => (&mut optics.horizontal, v),
            Self::Vignetting(v) => (&mut optics.vignetting, v),
            Self::RedFringe(v) => (&mut optics.red_fringe, v),
            Self::BlueFringe(v) => (&mut optics.blue_fringe, v),
        };
        *slot = value.clamp(-100, 100);
    }
}

/// How far each correction goes at its strongest: the distortion's
/// stretch at the corners, the keystone's narrowing at the top or side
/// edge, how much the corners are lightened, and how far a colour is
/// moved at the corners, as fractions.
const MOST_DISTORTION: f64 = 0.2;
const MOST_KEYSTONE: f64 = 0.6;
const MOST_VIGNETTING: f64 = 1.0;
const MOST_FRINGE: f64 = 0.004;

impl Optics {
    /// Whether no correction is set.
    #[must_use]
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// The bend for a picture of `width` by `height`, when there is one.
    #[must_use]
    pub fn warp(&self, width: f64, height: f64) -> Option<Warp> {
        let profiled = self.profile.as_ref().is_some_and(|profile| profile.bend.is_some());
        let bends = self.distortion != 0 || self.vertical != 0 || self.horizontal != 0;
        ((bends || profiled) && width > 0.0 && height > 0.0).then(|| Warp::new(self, width, height))
    }

    /// How a point of the camera picture of `width` by `height`, in
    /// pixels, is read: what its light is multiplied by, and how far red
    /// and blue are read from the middle, as multiples of its distance.
    #[must_use]
    pub fn lens(&self, point: (f64, f64), size: (f64, f64)) -> Lens {
        self.reading(size).lens(point)
    }

    /// The reading of a camera picture of `width` by `height`, worked out
    /// once for all its points.
    #[must_use]
    pub fn reading(&self, (width, height): (f64, f64)) -> Reading {
        let part = |amount: i8, most: f64| f64::from(amount) / 100.0 * most;
        Reading {
            centre: (width / 2.0, height / 2.0),
            unit: width.hypot(height) / 2.0,
            light: part(self.vignetting, MOST_VIGNETTING),
            red: part(self.red_fringe, MOST_FRINGE),
            blue: part(self.blue_fringe, MOST_FRINGE),
            profile: self.profile.as_ref().map(|profile| profile.fitted((width, height))),
        }
    }

    /// Whether reading a point needs [`Self::lens`]: its light or colours
    /// change across the picture.
    #[must_use]
    pub const fn reads_apart(&self) -> bool {
        let profiled = match &self.profile {
            Some(profile) => profile.reads_apart(),
            None => false,
        };
        self.vignetting != 0 || self.red_fringe != 0 || self.blue_fringe != 0 || profiled
    }

    /// Whether red or blue is read elsewhere than green, which takes three
    /// readings where the light alone takes one.
    #[must_use]
    pub fn moves_colours(&self) -> bool {
        let profiled = self.profile.as_ref().is_some_and(|profile| profile.fringe.is_some());
        self.red_fringe != 0 || self.blue_fringe != 0 || profiled
    }
}

/// How the points of one camera picture are read: the corrections set by
/// hand, as fractions at the corners, and the lens's profile over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    centre: (f64, f64),
    unit: f64,
    light: f64,
    red: f64,
    blue: f64,
    profile: Option<Fitted>,
}

impl Reading {
    /// How a point of the camera picture, in pixels, is read: what its
    /// light is multiplied by, and how far red and blue are read from the
    /// middle, as multiples of its distance.
    #[must_use]
    pub fn lens(&self, (x, y): (f64, f64)) -> Lens {
        let (dx, dy) = ((x - self.centre.0) / self.unit, (y - self.centre.1) / self.unit);
        let reach = dx.mul_add(dx, dy * dy);
        let (light, red, blue) = self.profile.map_or((1.0, 1.0, 1.0), |p| p.read((x, y)));
        Lens {
            light: self.light.mul_add(reach, 1.0).max(0.0) * light,
            red: self.red.mul_add(-reach, 1.0) * red,
            blue: self.blue.mul_add(-reach, 1.0) * blue,
        }
    }
}

/// What a point of the camera picture is read with: its light's factor,
/// and the scale about the middle that red and blue are read at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// The factor the point's light is multiplied by.
    pub light: f64,
    /// The scale about the middle that red is read at.
    pub red: f64,
    /// The scale about the middle that blue is read at.
    pub blue: f64,
}

/// Where each point of the corrected picture comes from on the camera
/// picture.
///
/// Points are measured from the middle in half-diagonals. The keystone is
/// a projection, so straight lines stay straight, and the distortion a
/// stretch that grows with the square of the distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    centre: (f64, f64),
    unit: f64,
    vertical: f64,
    horizontal: f64,
    distortion: f64,
    zoom: f64,
    profile: Option<Fitted>,
}

/// Points tried along each edge to find how far to enlarge.
const EDGE_POINTS: u32 = 48;
/// The stretch is kept from folding the picture over past this.
const LEAST_STRETCH: f64 = 0.05;

impl Warp {
    fn new(optics: &Optics, width: f64, height: f64) -> Self {
        let part = |amount: i8, most: f64| f64::from(amount) / 100.0 * most;
        let unit = width.hypot(height) / 2.0;
        // WHY: the keystone narrows the far edge by its share of the way from the middle
        let (top, side) = (height / 2.0 / unit, width / 2.0 / unit);
        let mut warp = Self {
            centre: (width / 2.0, height / 2.0),
            unit,
            vertical: part(optics.vertical, MOST_KEYSTONE) / top,
            horizontal: part(optics.horizontal, MOST_KEYSTONE) / side,
            distortion: -part(optics.distortion, MOST_DISTORTION),
            zoom: 1.0,
            profile: optics.profile.as_ref().map(|profile| profile.fitted((width, height))),
        };
        warp.zoom = warp.filling();
        warp
    }

    /// The camera-picture position, in pixels, under a point of the
    /// corrected picture in pixels.
    #[must_use]
    pub fn source(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (u, v) = ((x - self.centre.0) / self.unit, (y - self.centre.1) / self.unit);
        let (u, v) = (u / self.zoom, v / self.zoom);
        let down = self.vertical.mul_add(-v, self.horizontal.mul_add(u, 1.0));
        let (u, v) = (u / down, v / down);
        let stretch = self.distortion.mul_add(u.mul_add(u, v * v), 1.0).max(LEAST_STRETCH);
        let point = self.pixels((u * stretch, v * stretch));
        self.profile.map_or(point, |profile| profile.source(point))
    }

    /// The point of the corrected picture, in pixels, over a camera
    /// position in pixels: the way back from [`Self::source`].
    #[must_use]
    pub fn place(&self, point: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.profile.map_or(point, |profile| profile.place(point));
        let (su, sv) = ((x - self.centre.0) / self.unit, (y - self.centre.1) / self.unit);
        let reach = su.hypot(sv);
        let unstretched = self.unstretched(reach);
        let shrink = if reach > 0.0 { unstretched / reach } else { 1.0 };
        let (u, v) = (su * shrink, sv * shrink);
        let back = 1.0 / self.vertical.mul_add(v, self.horizontal.mul_add(-u, 1.0));
        let (u, v) = (u * back * self.zoom, v * back * self.zoom);
        self.pixels((u, v))
    }

    /// A point measured from the middle in half-diagonals, in pixels.
    const fn pixels(&self, (u, v): (f64, f64)) -> (f64, f64) {
        (u.mul_add(self.unit, self.centre.0), v.mul_add(self.unit, self.centre.1))
    }

    /// The distance from the middle that the stretch takes to `reach`,
    /// found by Newton's method: the stretch only moves points along their
    /// line through the middle.
    fn unstretched(&self, reach: f64) -> f64 {
        let k = self.distortion;
        let mut r = reach;
        for _ in 0..30 {
            let error = r.mul_add(k.mul_add(r * r, 1.0), -reach);
            let slope = (3.0 * k).mul_add(r * r, 1.0).max(LEAST_STRETCH);
            r -= error / slope;
        }
        r
    }

    /// How much the bent picture is enlarged.
    #[must_use]
    pub const fn zoom(&self) -> f64 {
        self.zoom
    }

    /// The least enlargement that reads every point of the edges from
    /// inside the camera picture, found by halving.
    fn filling(&self) -> f64 {
        let (mut low, mut high) = (0.5, 8.0);
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            if (Self { zoom: middle, ..*self }).edges_inside() {
                high = middle;
            } else {
                low = middle;
            }
        }
        high
    }

    fn edges_inside(&self) -> bool {
        let (width, height) = (self.centre.0 * 2.0, self.centre.1 * 2.0);
        let slack = 1e-6 * self.unit;
        let inside = |(x, y): (f64, f64)| {
            (-slack..=width + slack).contains(&x) && (-slack..=height + slack).contains(&y)
        };
        (0..=EDGE_POINTS).all(|step| {
            let along = f64::from(step) / f64::from(EDGE_POINTS);
            let points = [(along, 0.0), (along, 1.0), (0.0, along), (1.0, along)]
                .map(|(a, b)| self.source((a * width, b * height)));
            points.into_iter().all(inside)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::tests::close;
    use crate::develop::{Fringe, Term};

    fn optics(change: &Optic) -> Optics {
        let mut optics = Optics::default();
        change.apply(&mut optics);
        optics
    }

    #[test]
    fn corrections_clamp_and_nothing_set_bends_nothing() {
        assert_eq!(optics(&Optic::Vertical(-128)).vertical, -100);
        assert!(Optics::default().is_none() && Optics::default().warp(400.0, 300.0).is_none());
        let light = optics(&Optic::Vignetting(50));
        assert!(light.warp(400.0, 300.0).is_none() && light.reads_apart());
        assert!(!optics(&Optic::Distortion(10)).reads_apart());
    }

    #[test]
    fn only_fringes_move_red_and_blue_from_green() {
        for fringe in [Optic::RedFringe(1), Optic::BlueFringe(-1)] {
            assert!(optics(&fringe).moves_colours() && optics(&fringe).reads_apart());
        }
        for other in [Optic::Vignetting(50), Optic::Distortion(10)] {
            assert!(!optics(&other).moves_colours());
        }
        let shade = Some([Term::ONE; 3]);
        let mut lens =
            Profile { bend: None, fringe: None, shade, scale: Term::ONE, aspect: Term::ONE };
        let with = |lens| Optics { profile: Some(Box::new(lens)), ..Optics::default() };
        assert!(with(lens).reads_apart() && !with(lens).moves_colours());
        lens.fringe = Some(Fringe::Linear([Term::ONE; 2]));
        assert!(with(lens).moves_colours());
    }

    #[test]
    fn every_bend_goes_back_where_it_came_from() {
        let changes = [
            Optic::Distortion(100),
            Optic::Distortion(-100),
            Optic::Vertical(80),
            Optic::Horizontal(-60),
        ];
        for change in changes {
            let warp = optics(&change).warp(600.0, 400.0).expect("bends");
            for point in [(0.0, 0.0), (600.0, 400.0), (300.0, 200.0), (17.0, 389.0)] {
                assert!(close(warp.place(warp.source(point)), point), "{change:?} {point:?}");
            }
        }
    }

    #[test]
    fn a_keystone_reads_the_top_narrower_and_keeps_lines_straight() {
        let warp = optics(&Optic::Vertical(50)).warp(600.0, 400.0).expect("bends");
        let width = |y: f64| warp.source((600.0, y)).0 - warp.source((0.0, y)).0;
        assert!(width(0.0) < width(400.0), "the top is read from less of the picture");
        let [a, b, c] = [0.0, 200.0, 400.0].map(|y| warp.source((150.0, y)));
        let cross = (b.0 - a.0).mul_add(c.1 - a.1, -((b.1 - a.1) * (c.0 - a.0)));
        assert!(cross.abs() < 1e-6, "{cross}");
        let level = optics(&Optic::Horizontal(50)).warp(600.0, 400.0).expect("bends");
        let height = |x: f64| level.source((x, 400.0)).1 - level.source((x, 0.0)).1;
        assert!(height(600.0) < height(0.0), "the right is read from less");
    }

    #[test]
    fn straightened_barrels_read_the_middles_of_edges_further_in() {
        let warp = optics(&Optic::Distortion(100)).warp(600.0, 400.0).expect("bends");
        let (middle_of_top, corner) = (warp.source((300.0, 0.0)), warp.source((0.0, 0.0)));
        assert!(middle_of_top.1 < corner.1, "the top edge is read from a line bowed out");
        assert!(warp.zoom() < 1.0, "pulling in the edges leaves room to show more");
        let cushion = optics(&Optic::Distortion(-100)).warp(600.0, 400.0).expect("bends");
        assert!(cushion.zoom() > 1.0, "pushing out the corners is enlarged to fill");
        assert!(close(cushion.source((300.0, 200.0)), (300.0, 200.0)), "the middle stays");
    }

    #[test]
    fn every_edge_is_read_from_inside_the_picture() {
        for change in [Optic::Vertical(100), Optic::Horizontal(-100), Optic::Distortion(-100)] {
            let warp = optics(&change).warp(300.0, 500.0).expect("bends");
            assert!(warp.edges_inside(), "{change:?}");
            let tighter = Warp { zoom: warp.zoom() * 0.95, ..warp };
            assert!(!tighter.edges_inside(), "{change:?} is enlarged no more than it needs");
        }
    }

    #[test]
    fn the_lens_lightens_corners_and_moves_fringes() {
        let lens = optics(&Optic::Vignetting(100));
        let size = (400.0, 300.0);
        assert!((lens.lens((200.0, 150.0), size).light - 1.0).abs() < 1e-9, "not the middle");
        assert!((lens.lens((0.0, 0.0), size).light - 2.0).abs() < 1e-9, "doubled at a corner");
        let darker = optics(&Optic::Vignetting(-100)).lens((0.0, 0.0), size);
        assert!(darker.light.abs() < 1e-9);
        let fringe = optics(&Optic::RedFringe(100)).lens((400.0, 300.0), size);
        assert!(fringe.red < 1.0 && (fringe.blue - 1.0).abs() < 1e-12);
    }
}
