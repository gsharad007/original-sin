//! Colour by hue: eight bands round the colour wheel, each with its hue
//! turned and its saturation and lightness changed, blended smoothly from
//! one band to the next; and white balance picked from something that
//! should be grey.

use sin_cast::SaturatingFrom;

/// The bands, by the hue in the middle of each, in degrees.
pub const BANDS: [(&str, u16); 8] = [
    ("Red", 0),
    ("Orange", 30),
    ("Yellow", 60),
    ("Green", 120),
    ("Aqua", 180),
    ("Blue", 240),
    ("Purple", 270),
    ("Magenta", 300),
];

/// How far a band's hue turns at its strongest, in degrees either way.
const MOST_TURN: f32 = 30.0;

/// Each band's changes, from -100 to 100, nought leaving it be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bands {
    /// How far each band's hue turns.
    pub hue: [i8; 8],
    /// How much more or less colourful each band is.
    pub saturation: [i8; 8],
    /// How much lighter or darker each band is.
    pub lightness: [i8; 8],
}

/// Which of a band's three changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The hue, turned.
    Hue,
    /// How colourful it is.
    Saturation,
    /// How light it is.
    Lightness,
}

impl Bands {
    /// Whether no band is changed.
    #[must_use]
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// Sets one change of one band, by its place in [`BANDS`], kept from -100
    /// to 100; a band past the last is ignored.
    pub fn set(&mut self, band: usize, part: Part, value: i8) {
        let row = match part {
            Part::Hue => &mut self.hue,
            Part::Saturation => &mut self.saturation,
            Part::Lightness => &mut self.lightness,
        };
        if let Some(slot) = row.get_mut(band) {
            *slot = value.clamp(-100, 100);
        }
    }

    /// One change of one band, by its place in [`BANDS`]; nought for a band
    /// past the last.
    #[must_use]
    pub fn get(&self, band: usize, part: Part) -> i8 {
        let row = match part {
            Part::Hue => &self.hue,
            Part::Saturation => &self.saturation,
            Part::Lightness => &self.lightness,
        };
        row.get(band).copied().unwrap_or(0)
    }

    /// A colour, as levels from 0 to 255 with fractions, with its band's
    /// changes. Greys have no hue and are left be; the paler a colour, the
    /// less its lightness moves.
    #[must_use]
    pub fn apply(&self, [r, g, b]: [f32; 3]) -> [f32; 3] {
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = high - low;
        if chroma < 1e-3 {
            return [r, g, b];
        }
        let hue = hue_of([r, g, b], high, chroma);
        let [turn, more, light] = self.at(hue);
        let lightness = f32::midpoint(high, low);
        let reach = 255.0 - (2.0f32.mul_add(lightness, -255.0)).abs();
        let saturation = if reach > 1e-3 { (chroma / reach).min(1.0) } else { 0.0 };
        let saturation = (saturation * (1.0 + more)).clamp(0.0, 1.0);
        let towards = if light > 0.0 { 255.0 - lightness } else { lightness };
        let lightness = (light * 0.5 * saturation).mul_add(towards, lightness);
        from_hsl(turn.mul_add(MOST_TURN, hue).rem_euclid(360.0), saturation, lightness)
    }

    /// The turn, the change of saturation and the change of lightness, as
    /// fractions, at a hue: between the two bands either side, in step
    /// with how near each is.
    fn at(&self, hue: f32) -> [f32; 3] {
        let centre = |band: usize| {
            let middle = BANDS.get(band % 8).map_or(0.0, |&(_, middle)| f32::from(middle));
            middle + if band >= 8 { 360.0 } else { 0.0 }
        };
        let after = (1..=8).find(|&band| centre(band) > hue).unwrap_or(8);
        let before = after - 1;
        let share = (hue - centre(before)) / (centre(after) - centre(before));
        let blend = |row: &[i8; 8]| {
            let read = |band: usize| row.get(band % 8).copied().map_or(0.0, f32::from);
            let (a, b) = (read(before), read(after));
            (b - a).mul_add(share, a) / 100.0
        };
        [blend(&self.hue), blend(&self.saturation), blend(&self.lightness)]
    }
}

fn hue_of([r, g, b]: [f32; 3], high: f32, chroma: f32) -> f32 {
    let sector = if (high - r).abs() < f32::EPSILON {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if (high - g).abs() < f32::EPSILON {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    sector * 60.0
}

/// Hue in degrees, saturation from 0 to 1 and lightness from 0 to 255, as
/// levels of red, green and blue.
fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let chroma = (255.0 - (2.0f32.mul_add(lightness, -255.0)).abs()) * saturation;
    let sector = hue / 60.0;
    let second = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    let low = lightness - chroma / 2.0;
    let [r, g, b] = match u8::saturating_from(sector) {
        0 => [chroma, second, 0.0],
        1 => [second, chroma, 0.0],
        2 => [0.0, chroma, second],
        3 => [0.0, second, chroma],
        4 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    [r + low, g + low, b + low]
}

/// White balance taken from something that should be grey: what red and
/// blue are multiplied by, in thousandths of green's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Neutral {
    red: u16,
    blue: u16,
}

/// The gains a picked colour may ask for, in thousandths.
const GAINS: (u16, u16) = (250, 4000);

impl Neutral {
    /// From the colour picked on the photo as it comes from the camera,
    /// in levels from 0 to 255; none when it is too dark or too bright to
    /// say anything.
    #[must_use]
    pub fn picked([r, g, b]: [f64; 3]) -> Option<Self> {
        let usable = |v: f64| v.is_finite() && (4.0..252.0).contains(&v);
        if !(usable(r) && usable(g) && usable(b)) {
            return None;
        }
        Some(Self { red: thousandths(g / r), blue: thousandths(g / b) })
    }

    /// From gains in thousandths, as the sidecar keeps them.
    #[must_use]
    pub fn new(red: u16, blue: u16) -> Self {
        Self { red: red.clamp(GAINS.0, GAINS.1), blue: blue.clamp(GAINS.0, GAINS.1) }
    }

    /// Red's and blue's gains, in thousandths.
    #[must_use]
    pub const fn parts(self) -> (u16, u16) {
        (self.red, self.blue)
    }

    /// What red, green and blue are multiplied by, so that the colour
    /// picked turns grey and a grey keeps its brightness.
    #[must_use]
    pub fn gains(self) -> [f64; 3] {
        let (red, blue) = (f64::from(self.red) / 1000.0, f64::from(self.blue) / 1000.0);
        let brightness = 0.114f64.mul_add(blue, 0.299f64.mul_add(red, 0.587));
        [red, 1.0, blue].map(|gain| gain / brightness)
    }
}

fn thousandths(gain: f64) -> u16 {
    u16::saturating_from((gain * 1000.0).round().clamp(f64::from(GAINS.0), f64::from(GAINS.1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= within)
    }

    #[test]
    fn untouched_bands_and_greys_change_nothing() {
        let colours = [[200.0, 40.0, 30.0], [10.0, 120.0, 250.0], [90.0, 90.0, 90.0]];
        for colour in colours {
            assert!(near(Bands::default().apply(colour), colour, 0.01), "{colour:?}");
        }
        let mut bands = Bands::default();
        for band in 0..8 {
            bands.set(band, Part::Saturation, 100);
            bands.set(band, Part::Lightness, -100);
        }
        assert_eq!(bands.apply([90.0, 90.0, 90.0]), [90.0, 90.0, 90.0], "a grey has no hue");
    }

    #[test]
    fn a_band_changes_its_own_hues_and_fades_into_the_next() {
        let mut bands = Bands::default();
        bands.set(0, Part::Saturation, -100);
        let red = bands.apply([220.0, 30.0, 30.0]);
        assert!(near(red, [red[0]; 3], 0.5), "red loses its colour: {red:?}");
        let blue = [30.0, 60.0, 220.0];
        assert!(near(bands.apply(blue), blue, 0.5), "blue is another band");
        let between = bands.apply([220.0, 77.5, 30.0]);
        assert!(between[0] - between[2] > 50.0 && between[0] - between[2] < 150.0, "{between:?}");
        assert_eq!(bands.get(0, Part::Saturation), -100);
        assert_eq!(bands.get(9, Part::Hue), 0);
    }

    #[test]
    fn turning_a_hue_moves_it_round_the_wheel() {
        let mut bands = Bands::default();
        bands.set(3, Part::Hue, 100);
        let green = bands.apply([40.0, 200.0, 40.0]);
        assert!(green[2] > green[0] + 50.0, "green turns towards aqua: {green:?}");
        bands.set(7, Part::Hue, 100);
        let magenta = bands.apply([200.0, 40.0, 200.0]);
        assert!(magenta[0] > magenta[2], "magenta turns past 330 towards red: {magenta:?}");
    }

    #[test]
    fn lightness_moves_coloured_pixels_up_or_down() {
        let mut bands = Bands::default();
        bands.set(5, Part::Lightness, -100);
        let blue = [30.0, 60.0, 220.0];
        let darker = bands.apply(blue);
        assert!(darker.iter().sum::<f32>() < blue.iter().sum::<f32>() - 60.0, "{darker:?}");
        bands.set(5, Part::Lightness, 100);
        let lighter = bands.apply(blue);
        assert!(lighter.iter().sum::<f32>() > blue.iter().sum::<f32>() + 60.0, "{lighter:?}");
        bands.set(5, Part::Lightness, 127);
        assert_eq!(bands.lightness[5], 100, "clamped");
    }

    #[test]
    fn a_picked_colour_turns_grey_and_greys_keep_their_brightness() {
        let tungsten = [200.0, 150.0, 90.0];
        let neutral = Neutral::picked(tungsten).expect("usable");
        let gains = neutral.gains();
        let balanced: Vec<f64> = tungsten.iter().zip(gains).map(|(v, g)| v * g).collect();
        assert!((balanced[0] - balanced[1]).abs() < 0.5 && (balanced[2] - balanced[1]).abs() < 0.5);
        let grey = 0.114f64.mul_add(gains[2], 0.299f64.mul_add(gains[0], 0.587 * gains[1]));
        assert!((grey - 1.0).abs() < 1e-9);
        assert!(Neutral::picked([255.0, 200.0, 100.0]).is_none(), "clipped");
        assert!(Neutral::picked([2.0, 3.0, 3.0]).is_none(), "too dark");
        assert_eq!(Neutral::picked([250.0, 10.0, 10.0]).map(Neutral::parts), Some((250, 1000)));
        assert_eq!(Neutral::new(9000, 10).parts(), (4000, 250));
    }
}
