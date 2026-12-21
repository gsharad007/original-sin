//! Healing and cloning: a blemish covered with another part of the photo,
//! as Picasa's Retouch and Lightroom's spot removal do.

use super::{Spot, tenths, units};

/// A point on the photo as it comes from the camera, as fractions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Point {
    x: u16,
    y: u16,
}

impl Point {
    /// The point at these fractions across and down; none if either is out of
    /// range.
    #[must_use]
    pub fn new(x: f64, y: f64) -> Option<Self> {
        Some(Self { x: tenths(x)?, y: tenths(y)? })
    }

    /// The point across and down, as fractions.
    pub fn parts(self) -> [f64; 2] {
        [self.x, self.y].map(units)
    }
}

/// How a patch covers its spot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mend {
    /// The texture of another part, blended into the light and colour
    /// around the spot.
    Heal,
    /// Another part copied as it is.
    Clone,
}

/// A spot on the photo as it comes from the camera, covered from another
/// part of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Patch {
    /// The spot covered.
    pub spot: Spot,
    /// The middle of the part copied, or `None` to find the part nearby
    /// that matches best each time the photo is drawn.
    pub from: Option<Point>,
    /// How it is covered.
    pub mend: Mend,
}

impl Patch {
    /// Heals `spot` from the best match nearby.
    #[must_use]
    pub const fn heal(spot: Spot) -> Self {
        Self { spot, from: None, mend: Mend::Heal }
    }

    /// Covers `spot` with a copy of the part around `from`.
    #[must_use]
    pub const fn copy(spot: Spot, from: Point) -> Self {
        Self { spot, from: Some(from), mend: Mend::Clone }
    }

    /// How the patch is written to XMP: `heal x,y,r` with `,fx,fy` when
    /// the source is set, or `clone x,y,r,fx,fy`.
    pub(crate) fn written(self) -> String {
        let word = match self.mend {
            Mend::Heal => "heal",
            Mend::Clone => "clone",
        };
        let from = self.from.map(Point::parts).into_iter().flatten();
        let numbers: Vec<String> =
            self.spot.parts().into_iter().chain(from).map(|n| format!("{n:.4}")).collect();
        format!("{word} {}", numbers.join(","))
    }

    /// Reads what [`Self::written`] wrote.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let (word, rest) = text.trim().split_once(' ')?;
        let numbers: Vec<f64> = rest.split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let (spot, from) = match numbers[..] {
            [x, y, r] => (Spot::new(x, y, r)?, None),
            [x, y, r, fx, fy] => (Spot::new(x, y, r)?, Some(Point::new(fx, fy)?)),
            _ => return None,
        };
        match (word, from) {
            ("heal", from) => Some(Self { spot, from, mend: Mend::Heal }),
            ("clone", Some(from)) => Some(Self::copy(spot, from)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot() -> Spot {
        Spot::new(0.3, 0.4, 0.02).expect("spot")
    }

    #[test]
    fn patches_are_written_and_read_back() {
        let from = Point::new(0.35, 0.45).expect("point");
        for patch in [
            Patch::heal(spot()),
            Patch::copy(spot(), from),
            Patch { from: Some(from), ..Patch::heal(spot()) },
        ] {
            assert_eq!(Patch::read(&patch.written()), Some(patch), "{}", patch.written());
        }
        assert_eq!(Patch::heal(spot()).written(), "heal 0.3000,0.4000,0.0200");
    }

    #[test]
    fn odd_patches_are_refused() {
        for text in [
            "heal",
            "heal 0.1,0.2",
            "clone 0.1,0.2,0.03",
            "smudge 0.1,0.2,0.03",
            "heal 2,0.2,0.03",
            "clone 0.1,0.2,0.03,0.4,7",
        ] {
            assert_eq!(Patch::read(text), None, "{text}");
        }
        assert_eq!(Point::new(0.5, 1.5), None);
        assert_eq!(Point::new(0.25, 0.75).map(Point::parts), Some([0.25, 0.75]));
    }
}
