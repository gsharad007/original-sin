//! Colours changed by the bands their hues lie between.
//!
//! Every pixel takes the same steps whatever its colour, choosing between
//! what they give and never between what to do, so that the compiler works
//! many pixels at once.

use super::BANDS;

/// How far a band's hue turns at its strongest, in degrees either way.
const MOST_TURN: f32 = 30.0;

/// The hues from the middle of one band to the middle of the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Between {
    start: f32,
    width: f32,
    /// The turn, the change of saturation and of lightness at the start,
    /// in hundredths.
    from: [f32; 3],
    /// How much further each goes by the end.
    more: [f32; 3],
}

/// The bands' changes, made ready for many colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend([Between; 8]);

impl Blend {
    /// The changes of hue, saturation and lightness of each band.
    pub(super) fn new(changes: [&[i8; 8]; 3]) -> Self {
        let at = |band: usize| changes.map(|row| row.get(band % 8).copied().map_or(0.0, f32::from));
        let start = |band: usize| BANDS.get(band).map_or(360.0, |&(_, middle)| f32::from(middle));
        Self([0, 1, 2, 3, 4, 5, 6, 7].map(|band| {
            let ([turn, colour, light], next, from) = (at(band), at(band + 1), start(band));
            let more = [next[0] - turn, next[1] - colour, next[2] - light];
            let width = start(band + 1) - from;
            Between { start: from, width, from: [turn, colour, light], more }
        }))
    }

    /// A colour, as levels from 0 to 255 with fractions, with its band's
    /// changes. Greys have no hue and are left be; the paler a colour, the
    /// less its lightness moves.
    #[inline]
    #[must_use]
    pub fn apply(&self, [r, g, b]: [f32; 3]) -> [f32; 3] {
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let (chroma, light) = (high - low, f32::midpoint(high, low));
        let hue = hue_of([r, g, b], high, chroma);
        let [red, green, blue] = self.moved([hue, saturation_of(chroma, light), light]);
        let unless_grey = |changed: f32, own: f32| if chroma < 1e-3 { own } else { changed };
        [unless_grey(red, r), unless_grey(green, g), unless_grey(blue, b)]
    }

    /// Red, green and blue of a hue, saturation and lightness once its
    /// band's changes are made.
    #[inline]
    fn moved(&self, [hue, saturation, lightness]: [f32; 3]) -> [f32; 3] {
        let [turn, more, light] = self.at(hue);
        let saturation = (saturation * (1.0 + more)).clamp(0.0, 1.0);
        let towards = if light > 0.0 { 255.0 - lightness } else { lightness };
        let lightness = (light * 0.5 * saturation).mul_add(towards, lightness);
        from_hsl(turn.mul_add(MOST_TURN, hue), saturation, lightness)
    }

    /// The turn, the change of saturation and the change of lightness, as
    /// fractions, at a hue: between the two bands either side, in step
    /// with how near each is.
    #[inline]
    fn at(&self, hue: f32) -> [f32; 3] {
        let [first, others @ ..] = self.0;
        let reached = |here, next: Between| if next.start <= hue { next } else { here };
        let Between { start, width, from, more } = others.into_iter().fold(first, reached);
        let share = (hue - start) / width;
        let part = |from: f32, more: f32| more.mul_add(share, from) / 100.0;
        [part(from[0], more[0]), part(from[1], more[1]), part(from[2], more[2])]
    }
}

/// The hue in degrees of a colour, given the most of its three and how far
/// the least is from it.
#[inline]
fn hue_of([r, g, b]: [f32; 3], high: f32, chroma: f32) -> f32 {
    let red = (g - b) / chroma;
    let red = if red < 0.0 { red + 6.0 } else { red };
    let (green, blue) = ((b - r) / chroma + 2.0, (r - g) / chroma + 4.0);
    let others = if (high - g).abs() < f32::EPSILON { green } else { blue };
    let sector = if (high - r).abs() < f32::EPSILON { red } else { others };
    sector * 60.0
}

/// How colourful a colour is, from 0 to 1, for how light it is.
#[inline]
fn saturation_of(chroma: f32, lightness: f32) -> f32 {
    let reach = 255.0 - (2.0f32.mul_add(lightness, -255.0)).abs();
    if reach > 1e-3 { (chroma / reach).min(1.0) } else { 0.0 }
}

/// Hue in degrees, up to a turn past either end, saturation from 0 to 1
/// and lightness from 0 to 255, as levels of red, green and blue.
#[inline]
fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let chroma = (255.0 - (2.0f32.mul_add(lightness, -255.0)).abs()) * saturation;
    let sector = once_round(hue) / 60.0;
    let pair = (sector * 0.5).floor().mul_add(-2.0, sector);
    let second = chroma * (1.0 - (pair - 1.0).abs());
    let low = lightness - chroma / 2.0;
    let within = |far: f32, share: f32, other: f32| if far < 1.0 { share } else { other };
    let level = |far: f32| within(far, chroma, within(far - 1.0, second, 0.0)) + low;
    [level(3.0 - (sector - 3.0).abs()), level((sector - 2.0).abs()), level((sector - 4.0).abs())]
}

/// A hue up to a turn past either end, from 0 to 360.
#[inline]
fn once_round(hue: f32) -> f32 {
    let up = if hue < 0.0 { hue + 360.0 } else { hue };
    if up >= 360.0 { up - 360.0 } else { up }
}

#[cfg(test)]
mod tests;
