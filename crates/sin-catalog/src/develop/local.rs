//! Local adjustments: light and colour changed in one part of the photo,
//! as Lightroom's radial and graduated filters do. Places are on the photo
//! as it comes from the camera, so they stay put when the crop changes.

use super::{Point, Spot};

/// Where a local adjustment works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    /// Full inside a circle, fading out across its outer half; or, when
    /// `outside`, the other way round.
    Radial {
        /// The circle, on the camera picture.
        spot: Spot,
        /// Whether it works outside the circle rather than in it.
        outside: bool,
    },
    /// Full at `from`, fading to nothing at `to`, and nothing past it.
    Graduated {
        /// Where it is full.
        from: Point,
        /// Where it has faded to nothing.
        to: Point,
    },
}

/// Light and colour changed in one area, each from -100 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Local {
    /// Where it works.
    pub area: Area,
    /// Light, more above nought.
    pub exposure: i8,
    /// Colour, more above nought.
    pub saturation: i8,
    /// Warmth, more yellow above nought and more blue below.
    pub warmth: i8,
}

impl Local {
    /// A fresh adjustment: a graduated one darkens, as for a bright sky,
    /// and a radial one lightens, as for a face.
    #[must_use]
    pub const fn new(area: Area) -> Self {
        let exposure = match area {
            Area::Radial { .. } => 25,
            Area::Graduated { .. } => -30,
        };
        Self { area, exposure, saturation: 0, warmth: 0 }
    }

    /// The same with every amount kept within -100 to 100.
    #[must_use]
    pub fn clamped(self) -> Self {
        let amount = |value: i8| value.clamp(-100, 100);
        Self {
            exposure: amount(self.exposure),
            saturation: amount(self.saturation),
            warmth: amount(self.warmth),
            ..self
        }
    }

    /// How it is written to XMP: `radial x,y,r in e,s,w` (or `out`), or
    /// `graduated fx,fy,tx,ty e,s,w`.
    pub(crate) fn written(self) -> String {
        let amounts = format!("{},{},{}", self.exposure, self.saturation, self.warmth);
        let numbers =
            |parts: &[f64]| parts.iter().map(|p| format!("{p:.4}")).collect::<Vec<_>>().join(",");
        match self.area {
            Area::Radial { spot, outside } => {
                let side = if outside { "out" } else { "in" };
                format!("radial {} {side} {amounts}", numbers(&spot.parts()))
            }
            Area::Graduated { from, to } => {
                let ends: Vec<f64> = from.parts().into_iter().chain(to.parts()).collect();
                format!("graduated {} {amounts}", numbers(&ends))
            }
        }
    }

    /// Reads what [`Self::written`] wrote.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let (area, amounts) = area_of(&words)?;
        let amounts: Vec<i8> = amounts.split(',').filter_map(|n| n.parse().ok()).collect();
        let [exposure, saturation, warmth] = amounts[..] else { return None };
        Some(Self { area, exposure, saturation, warmth }.clamped())
    }
}

/// The area a written local adjustment names, and the words left: its
/// amounts.
fn area_of<'a>(words: &[&'a str]) -> Option<(Area, &'a str)> {
    let numbers =
        |word: &str| -> Vec<f64> { word.split(',').filter_map(|n| n.parse().ok()).collect() };
    match *words {
        ["radial", place, side, amounts] => {
            let [x, y, radius] = numbers(place)[..] else { return None };
            let outside = match side {
                "in" => false,
                "out" => true,
                _ => return None,
            };
            Some((Area::Radial { spot: Spot::new(x, y, radius)?, outside }, amounts))
        }
        ["graduated", ends, amounts] => {
            let [fx, fy, tx, ty] = numbers(ends)[..] else { return None };
            Some((Area::Graduated { from: Point::new(fx, fy)?, to: Point::new(tx, ty)? }, amounts))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radial(outside: bool) -> Area {
        Area::Radial { spot: Spot::new(0.5, 0.4, 0.2).expect("spot"), outside }
    }

    fn graduated() -> Area {
        let (from, to) = (Point::new(0.5, 0.0), Point::new(0.5, 0.45));
        Area::Graduated { from: from.expect("from"), to: to.expect("to") }
    }

    #[test]
    fn local_adjustments_are_written_and_read_back() {
        let warm = Local { warmth: 40, saturation: -20, ..Local::new(radial(true)) };
        for local in [Local::new(radial(false)), warm, Local::new(graduated())] {
            assert_eq!(Local::read(&local.written()), Some(local), "{}", local.written());
        }
        assert_eq!(
            Local::new(graduated()).written(),
            "graduated 0.5000,0.0000,0.5000,0.4500 -30,0,0"
        );
        assert_eq!(
            (Local::new(radial(false)).exposure, Local::new(graduated()).exposure),
            (25, -30)
        );
    }

    #[test]
    fn odd_local_adjustments_are_refused_or_clamped() {
        for text in [
            "radial 0.5,0.5 in 1,2,3",
            "radial 0.5,0.5,0.2 sideways 1,2,3",
            "radial 0.5,0.5,0.2 in 1,2",
            "graduated 0.5,0.5,0.5 1,2,3",
            "graduated 0.5,0.5,0.5,1.5 1,2,3",
            "spiral 0.5 1,2,3",
            "",
        ] {
            assert_eq!(Local::read(text), None, "{text:?}");
        }
        let loud = Local::read("radial 0.5,0.5,0.2 in -128,127,0").expect("loud");
        assert_eq!((loud.exposure, loud.saturation), (-100, 100));
    }
}
