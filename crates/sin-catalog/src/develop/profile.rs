//! A lens's measured faults, worked out for one photo: how its picture
//! is bowed, how far red and blue are spread from green, and how its
//! corners darken. The models, their scaling to the picture and the
//! order they are undone in are lensfun's, so a profile from its
//! database corrects a photo here as it does in the programs that share
//! the database (ADR 0055).
//!
//! Each model maps a point of the corrected picture to where it lies on
//! the camera picture, which is the way the picture is drawn: every
//! output pixel is read from the camera picture.

/// A coefficient kept as the bits of the `f32` the database gives, so
/// profiles compare and hash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Term(u32);

impl Term {
    /// The coefficient one.
    pub const ONE: Self = Self(0x3F80_0000);

    /// A finite coefficient; nought is kept one way however it is signed.
    #[must_use]
    pub fn new(value: f32) -> Option<Self> {
        let value = if value == 0.0 { 0.0 } else { value };
        value.is_finite().then(|| Self(value.to_bits()))
    }

    /// The coefficient.
    #[must_use]
    pub fn get(self) -> f64 {
        f64::from(f32::from_bits(self.0))
    }
}

/// How a lens bows the picture, as lensfun's distortion models, mapping
/// a corrected radius `r` to the camera picture's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bend {
    /// `r (1 - k1 + k1 r^2)`.
    Poly3([Term; 1]),
    /// `r (1 + k1 r^2 + k2 r^4)`.
    Poly5([Term; 2]),
    /// `r (a r^3 + b r^2 + c r + 1 - a - b - c)`, as Hugin and `PTLens`.
    PtLens([Term; 3]),
}

impl Bend {
    /// The camera picture's radius over the corrected one's at `r`.
    fn factor(self, r: f64) -> f64 {
        match self {
            Self::Poly3([k1]) => k1.get().mul_add(r.mul_add(r, -1.0), 1.0),
            Self::Poly5([k1, k2]) => {
                let r2 = r * r;
                k2.get().mul_add(r2 * r2, k1.get().mul_add(r2, 1.0))
            }
            Self::PtLens([a, b, c]) => {
                let (a, b, c) = (a.get(), b.get(), c.get());
                a.mul_add(r, b).mul_add(r, c).mul_add(r, 1.0 - a - b - c)
            }
        }
    }

    /// How fast the camera picture's radius grows with the corrected one.
    fn slope(self, r: f64) -> f64 {
        match self {
            Self::Poly3([k1]) => (3.0 * k1.get()).mul_add(r * r, 1.0 - k1.get()),
            Self::Poly5([k1, k2]) => {
                let r2 = r * r;
                (5.0 * k2.get()).mul_add(r2 * r2, (3.0 * k1.get()).mul_add(r2, 1.0))
            }
            Self::PtLens([a, b, c]) => {
                let (a, b, c) = (a.get(), b.get(), c.get());
                let cubic = (4.0 * a).mul_add(r, 3.0 * b).mul_add(r, 2.0 * c);
                cubic.mul_add(r, 1.0 - a - b - c)
            }
        }
    }

    /// A model by its name in lensfun's database, its terms nought.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "poly3" => Self::Poly3([Term::default()]),
            "poly5" => Self::Poly5([Term::default(); 2]),
            "ptlens" => Self::PtLens([Term::default(); 3]),
            _ => return None,
        })
    }

    /// The model's name in lensfun's database.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Poly3(_) => "poly3",
            Self::Poly5(_) => "poly5",
            Self::PtLens(_) => "ptlens",
        }
    }

    /// The terms in lensfun's order, for interpolating between focal
    /// lengths.
    #[must_use]
    pub fn terms(self) -> Vec<Term> {
        match self {
            Self::Poly3(terms) => terms.to_vec(),
            Self::Poly5(terms) => terms.to_vec(),
            Self::PtLens(terms) => terms.to_vec(),
        }
    }

    /// The same model with other terms, in lensfun's order.
    #[must_use]
    pub fn with(self, terms: &[Term]) -> Option<Self> {
        Some(match self {
            Self::Poly3(_) => Self::Poly3(terms.try_into().ok()?),
            Self::Poly5(_) => Self::Poly5(terms.try_into().ok()?),
            Self::PtLens(_) => Self::PtLens(terms.try_into().ok()?),
        })
    }
}

/// How far a lens spreads red and blue from green, as lensfun's models
/// of lateral chromatic aberration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fringe {
    /// Red and blue read at `kr` and `kb` times the distance: the terms
    /// are kr and kb.
    Linear([Term; 2]),
    /// Each read at `r (b r^2 + c r + v)`: the terms are vr, vb, cr, cb, br
    /// and bb.
    Poly3([Term; 6]),
}

impl Fringe {
    /// The scales red and blue are read at, at radius `r`.
    fn scales(self, r: f64) -> (f64, f64) {
        match self {
            Self::Linear([red, blue]) => (red.get(), blue.get()),
            Self::Poly3([vr, vb, cr, cb, br, bb]) => {
                let at =
                    |v: Term, c: Term, b: Term| b.get().mul_add(r, c.get()).mul_add(r, v.get());
                (at(vr, cr, br), at(vb, cb, bb))
            }
        }
    }

    /// A model by its name in lensfun's database, its terms to be filled in.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "linear" => Self::Linear([Term::ONE; 2]),
            "poly3" => Self::Poly3([Term::default(); 6]),
            _ => return None,
        })
    }

    /// The model's name in lensfun's database.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linear(_) => "linear",
            Self::Poly3(_) => "poly3",
        }
    }

    /// Its terms, in lensfun's order.
    #[must_use]
    pub fn terms(self) -> Vec<Term> {
        match self {
            Self::Linear(terms) => terms.to_vec(),
            Self::Poly3(terms) => terms.to_vec(),
        }
    }

    /// The same model with other terms, in lensfun's order; none if there are
    /// not as many as it takes.
    #[must_use]
    pub fn with(self, terms: &[Term]) -> Option<Self> {
        Some(match self {
            Self::Linear(_) => Self::Linear(terms.try_into().ok()?),
            Self::Poly3(_) => Self::Poly3(terms.try_into().ok()?),
        })
    }
}

/// A lens's faults at one focal length and aperture, and the camera it
/// was measured on against the one that took the photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Profile {
    /// How the lens bends straight lines, if measured.
    pub bend: Option<Bend>,
    /// How it spreads red and blue from green, if measured.
    pub fringe: Option<Fringe>,
    /// The darkening, as `1 + k1 r^2 + k2 r^4 + k3 r^6` of the light, with
    /// the radius one at the corner.
    pub shade: Option<[Term; 3]>,
    /// The crop factor of the camera the lens was measured on over the
    /// photo's camera's.
    pub scale: Term,
    /// The longer side over the shorter of the camera the lens was
    /// measured on.
    pub aspect: Term,
}

/// The darkening is never undone by more than this many times.
const MOST_LIGHTENING: f64 = 8.0;

impl Profile {
    /// The profile laid over a camera picture of `width` by `height`.
    #[must_use]
    pub fn fitted(self, (width, height): (f64, f64)) -> Fitted {
        let (long, short) = (width.max(height), width.min(height).max(1.0));
        let measured = self.aspect.get().hypot(1.0);
        // WHY: one unit is half the measuring camera's short side; crop factors compare diagonals
        let correction = self.scale.get() * measured / (long / short).hypot(1.0);
        Fitted {
            profile: self,
            centre: (width / 2.0, height / 2.0),
            unit: 2.0 / short * correction,
            corner: 1.0 / measured,
        }
    }

    /// Whether the profile changes the light or the colours read at a point,
    /// not only where the point is read from.
    #[must_use]
    pub const fn reads_apart(&self) -> bool {
        self.fringe.is_some() || self.shade.is_some()
    }

    /// The profile as sidecar text: the bend, the fringes and the
    /// shading, each its model and terms or a dash, then the scale and
    /// aspect, apart by semicolons.
    #[must_use]
    pub fn written(&self) -> String {
        let part = |model: Option<&str>, terms: &[Term]| {
            let terms = terms.iter().map(|t| f32::from_bits(t.0).to_string());
            model.into_iter().map(str::to_owned).chain(terms).collect::<Vec<_>>().join(" ")
        };
        let dash = || "-".to_owned();
        let bend = self.bend.map_or_else(dash, |bend| part(Some(bend.name()), &bend.terms()));
        let fringe = self.fringe.map_or_else(dash, |f| part(Some(f.name()), &f.terms()));
        let shade = self.shade.map_or_else(dash, |shade| part(Some("pa"), &shade));
        [bend, fringe, shade, part(None, &[self.scale, self.aspect])].join(";")
    }

    /// A profile from [`Self::written`] text, if it reads whole.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let [bend, fringe, shade, sizes] = text.split(';').collect::<Vec<_>>()[..] else {
            return None;
        };
        let (bend, fringe) = (bend_of(bend).ok()?, fringe_of(fringe).ok()?);
        let shade = shade_of(shade).ok()?;
        let [scale, aspect] = terms_of(sizes.split_whitespace())?.try_into().ok()?;
        Some(Self { bend, fringe, shade, scale, aspect })
    }
}

/// A part of the written text: its model, or none for a dash, and terms.
/// A part of a written profile that could not be read.
struct Unread;

/// The distortion part as written, `-` for none.
fn bend_of(part: &str) -> Result<Option<Bend>, Unread> {
    match model_and_terms(part).ok_or(Unread)? {
        (None, _) => Ok(None),
        (Some(model), terms) => {
            Bend::named(model).and_then(|b| b.with(&terms)).map(Some).ok_or(Unread)
        }
    }
}

/// The fringe part as written, `-` for none.
fn fringe_of(part: &str) -> Result<Option<Fringe>, Unread> {
    match model_and_terms(part).ok_or(Unread)? {
        (None, _) => Ok(None),
        (Some(model), terms) => {
            Fringe::named(model).and_then(|f| f.with(&terms)).map(Some).ok_or(Unread)
        }
    }
}

/// The vignetting part as written, `-` for none; only lensfun's `pa`
/// model is read.
fn shade_of(part: &str) -> Result<Option<[Term; 3]>, Unread> {
    match model_and_terms(part).ok_or(Unread)? {
        (None, _) => Ok(None),
        (Some("pa"), terms) => terms.try_into().map(Some).map_err(|_| Unread),
        _ => Err(Unread),
    }
}

fn model_and_terms(part: &str) -> Option<(Option<&str>, Vec<Term>)> {
    let mut words = part.split_whitespace();
    let model = words.next()?;
    Some(((model != "-").then_some(model), terms_of(words)?))
}

fn terms_of<'a>(words: impl Iterator<Item = &'a str>) -> Option<Vec<Term>> {
    words.map(|word| Term::new(word.parse().ok()?)).collect()
}

/// A profile over a picture of one size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    profile: Profile,
    centre: (f64, f64),
    /// Pixels to lensfun's units.
    unit: f64,
    /// Lensfun's units to the darkening's, with the corner at one.
    corner: f64,
}

impl Fitted {
    /// A point from the middle in lensfun's units, and its distance.
    fn centred(&self, (x, y): (f64, f64)) -> (f64, f64, f64) {
        let (u, v) = ((x - self.centre.0) * self.unit, (y - self.centre.1) * self.unit);
        (u, v, u.hypot(v))
    }

    fn pixels(&self, (u, v): (f64, f64)) -> (f64, f64) {
        (u.mul_add(1.0 / self.unit, self.centre.0), v.mul_add(1.0 / self.unit, self.centre.1))
    }

    /// Whether the profile bends the picture.
    #[must_use]
    pub const fn bends(&self) -> bool {
        self.profile.bend.is_some()
    }

    /// The camera-picture position, in pixels, under a point of the
    /// corrected picture.
    #[must_use]
    pub fn source(&self, point: (f64, f64)) -> (f64, f64) {
        let Some(bend) = self.profile.bend else { return point };
        let (u, v, r) = self.centred(point);
        let factor = bend.factor(r);
        self.pixels((u * factor, v * factor))
    }

    /// The point of the corrected picture over a camera position: the
    /// way back from [`Self::source`], by Newton's method along the line
    /// through the middle.
    #[must_use]
    pub fn place(&self, point: (f64, f64)) -> (f64, f64) {
        let Some(bend) = self.profile.bend else { return point };
        let (u, v, reach) = self.centred(point);
        if reach <= 0.0 {
            return point;
        }
        let mut r = reach;
        for _ in 0..30 {
            let error = r.mul_add(bend.factor(r), -reach);
            r -= error / bend.slope(r).max(0.05);
        }
        self.pixels((u * r / reach, v * r / reach))
    }

    /// At a camera-picture position: what its light is multiplied by,
    /// and the scales about the middle that red and blue are read at.
    #[must_use]
    pub fn read(&self, point: (f64, f64)) -> (f64, f64, f64) {
        let (_, _, r) = self.centred(point);
        let (red, blue) = self.profile.fringe.map_or((1.0, 1.0), |fringe| fringe.scales(r));
        let light = self.profile.shade.map_or(1.0, |[k1, k2, k3]| {
            let r2 = (r * self.corner).powi(2);
            let shade = k3.get().mul_add(r2, k2.get()).mul_add(r2, k1.get()).mul_add(r2, 1.0);
            1.0 / shade.max(1.0 / MOST_LIGHTENING)
        });
        (light, red, blue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(value: f32) -> Term {
        Term::new(value).expect("finite")
    }

    fn profile(bend: Option<Bend>) -> Profile {
        Profile { bend, fringe: None, shade: None, scale: Term::ONE, aspect: term(1.5) }
    }

    fn close((ax, ay): (f64, f64), (bx, by): (f64, f64)) -> bool {
        (ax - bx).abs() < 1e-6 && (ay - by).abs() < 1e-6
    }

    #[test]
    fn terms_compare_by_value_and_refuse_what_is_not_a_number() {
        assert_eq!(Term::new(-0.0), Term::new(0.0));
        assert_eq!(Term::new(f32::NAN), None);
        assert!(
            (term(0.25).get() - 0.25).abs() < f64::EPSILON
                && (Term::ONE.get() - 1.0).abs() < f64::EPSILON
        );
    }

    #[test]
    fn one_is_half_the_short_side_of_the_camera_measured_on() {
        // WHY: on the measuring camera's 3:2 picture one unit from the middle is half its height
        let fitted = profile(Some(Bend::Poly3([term(0.1)]))).fitted((600.0, 400.0));
        let (_, _, r) = fitted.centred((300.0, 400.0));
        assert!((r - 1.0).abs() < 1e-12);
        let half = Profile { scale: term(0.5), ..fitted.profile }.fitted((600.0, 400.0));
        assert!((half.centred((300.0, 400.0)).2 - 0.5).abs() < 1e-12);
        let square = profile(None).fitted((800.0, 600.0));
        let wide = profile(None).fitted((600.0 * 1.2, 400.0 * 1.2));
        let corner = |f: &Fitted, (w, h): (f64, f64)| f.centred((w, h)).2;
        let (a, b) = (corner(&square, (800.0, 600.0)), corner(&wide, (720.0, 480.0)));
        assert!((a - b).abs() < 1e-9, "{a} {b}");
    }

    #[test]
    fn each_bend_follows_its_formula_and_comes_back() {
        let bends = [
            Bend::Poly3([term(-0.05)]),
            Bend::Poly5([term(0.04), term(-0.01)]),
            Bend::PtLens([term(0.01986), term(-0.06874), term(0.05166)]),
        ];
        for bend in bends {
            let fitted = profile(Some(bend)).fitted((600.0, 400.0));
            assert!(close(fitted.source((300.0, 200.0)), (300.0, 200.0)), "the middle stays");
            for point in [(0.0, 0.0), (600.0, 400.0), (450.0, 120.0), (13.0, 390.0)] {
                assert!(close(fitted.place(fitted.source(point)), point), "{bend:?} {point:?}");
            }
            let from = fitted.source((300.0, 0.0));
            let expected = (-200.0f64).mul_add(bend.factor(1.0), 200.0);
            assert!((from.1 - expected).abs() < 1e-9, "{bend:?}");
        }
        let pt = Bend::PtLens([term(0.02), term(-0.07), term(0.05)]);
        assert!((pt.factor(1.0) - 1.0).abs() < 1e-7);
    }

    #[test]
    fn fringes_scale_red_and_blue_and_shading_lightens_the_corners() {
        let fringe = Fringe::Poly3([1.001, 0.999, 0.0, 0.0, 0.001, -0.001].map(term));
        let shade = Some([term(-0.5), term(0.1), term(0.0)]);
        let lens = Profile { fringe: Some(fringe), shade, ..profile(None) };
        let fitted = lens.fitted((600.0, 400.0));
        let (light, red, blue) = fitted.read((300.0, 200.0));
        assert!(
            (light - 1.0).abs() < 1e-12
                && (red - 1.001).abs() < 1e-6
                && (blue - 0.999).abs() < 1e-6
        );
        let (corner, red, blue) = fitted.read((0.0, 0.0));
        let darkened = 1.0 - 0.5 + 0.1;
        assert!((corner - 1.0 / darkened).abs() < 1e-6, "the corner is one: {corner}");
        assert!(red > 1.001 && blue < 0.999);
        let linear = Fringe::Linear([term(1.002), term(0.998)]);
        assert_eq!(linear.scales(0.7), (term(1.002).get(), term(0.998).get()));
        assert!(lens.reads_apart() && !profile(None).reads_apart());
    }

    #[test]
    fn profiles_are_written_and_read_back_whole() {
        let fringe = [1.000_321_1, 1.000_066_7, 0.0, 0.0, -0.000_002_5, 0.000_012_5];
        let full = Profile {
            bend: Some(Bend::PtLens([term(0.01986), term(-0.06874), term(0.05166)])),
            fringe: Some(Fringe::Poly3(fringe.map(term))),
            shade: Some([-2.1271, 2.6641, -1.2836].map(term)),
            scale: term(1.613 / 1.6),
            aspect: term(1.5),
        };
        for profile in [full, profile(Some(Bend::Poly5([term(0.1), term(-0.2)]))), profile(None)] {
            assert_eq!(Profile::read(&profile.written()), Some(profile), "{}", profile.written());
        }
        assert_eq!(profile(None).written(), "-;-;-;1 1.5");
        for bad in ["", "-;-;-", "warp 1;-;-;1 1.5", "-;-;pa 1 2;1 1.5", "-;-;-;1", "-;-;-;1 x"] {
            assert_eq!(Profile::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn models_are_known_by_lensfuns_names() {
        assert_eq!(Bend::named("acm"), None);
        assert_eq!(Fringe::named("linear").map(Fringe::name), Some("linear"));
        assert_eq!(Bend::named("poly5").map(Bend::name), Some("poly5"));
    }

    #[test]
    fn darkening_is_undone_within_bounds_and_terms_go_round() {
        let shade = Some([term(-2.0), term(0.0), term(0.0)]);
        let fitted = Profile { shade, ..profile(None) }.fitted((600.0, 400.0));
        assert!((fitted.read((0.0, 0.0)).0 - MOST_LIGHTENING).abs() < 1e-9);
        let bend = Bend::PtLens([term(0.1), term(0.2), term(0.3)]);
        assert_eq!(bend.with(&bend.terms()), Some(bend));
        assert_eq!(bend.with(&[Term::ONE]), None);
        let fringe = Fringe::Linear([term(1.0), term(1.0)]);
        assert_eq!(fringe.with(&fringe.terms()), Some(fringe));
        let none = profile(None).fitted((10.0, 10.0));
        assert!(!none.bends() && close(none.place((1.0, 2.0)), (1.0, 2.0)));
        assert!(close(none.source((1.0, 2.0)), (1.0, 2.0)));
    }
}
