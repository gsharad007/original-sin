//! A sensor's colour filter: which colour each of its places sees.

use super::tiff::Ifd;

const REPEAT: u16 = 33421;
const COLOURS: u16 = 33422;

/// A colour filter that repeats across and down the sensor, row by row;
/// 0 is red, 1 green and 2 blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pattern {
    /// One red, two greens and one blue in every 2 by 2 places.
    Bayer([[u8; 2]; 2]),
    /// Fujifilm's X-Trans, which repeats every 6 by 6.
    XTrans([[u8; 6]; 6]),
}

impl Pattern {
    /// The filter a directory's tags give: 2 by 2 when they do not say how
    /// often it repeats.
    pub(super) fn tagged(ifd: &Ifd<'_>) -> Option<Self> {
        let repeat = ifd.numbers(REPEAT).unwrap_or_else(|| vec![2, 2]);
        let colours = ifd.bytes(COLOURS)?;
        match repeat[..] {
            [2, 2] => Self::of(colours).filter(|found| found.block() == 2),
            [6, 6] => Self::of(colours).filter(|found| found.block() == 3),
            _ => None,
        }
    }

    /// The filter of these colours, four or thirty-six of them, row by row.
    pub(super) fn of(colours: &[u8]) -> Option<Self> {
        if colours.iter().any(|&colour| colour > 2) {
            return None;
        }
        match colours.len() {
            4 => Some(Self::Bayer(rows(colours)?)),
            36 => Some(Self::XTrans(rows(colours)?)),
            _ => None,
        }
    }

    /// The colour at `x`, `y`.
    pub(super) fn colour(&self, x: usize, y: usize) -> usize {
        let colour = match self {
            Self::Bayer(rows) => rows.get(y % 2).and_then(|row| row.get(x % 2)),
            Self::XTrans(rows) => rows.get(y % 6).and_then(|row| row.get(x % 6)),
        };
        colour.map_or(1, |&colour| usize::from(colour))
    }

    /// The colours along row `y` from the left, without end.
    pub(super) fn along(&self, y: usize) -> impl Iterator<Item = usize> {
        let row = match self {
            Self::Bayer(rows) => rows.get(y % 2).map(<[u8; 2]>::as_slice),
            Self::XTrans(rows) => rows.get(y % 6).map(<[u8; 6]>::as_slice),
        };
        row.unwrap_or_default().iter().cycle().map(|&colour| usize::from(colour))
    }

    /// The value its colour has at each place of a row `width` long, for
    /// each row until the filter repeats.
    pub(super) fn spread(&self, values: [f32; 3], width: usize) -> Vec<Vec<f32>> {
        let value = |colour: usize| values.get(colour).copied().unwrap_or_default();
        let row = |y: usize| self.along(y).take(width).map(value).collect();
        (0..self.repeat()).map(row).collect()
    }

    /// How many rows down the filter repeats.
    const fn repeat(&self) -> usize {
        match self {
            Self::Bayer(_) => 2,
            Self::XTrans(_) => 6,
        }
    }

    /// The filter as it falls on the part of the sensor from `left`, `top`.
    pub(super) fn from(self, (left, top): (usize, usize)) -> Self {
        match self {
            Self::Bayer(rows) => Self::Bayer(moved(rows, (left, top))),
            Self::XTrans(rows) => Self::XTrans(moved(rows, (left, top))),
        }
    }

    /// How many places across the smallest block is that sees all three
    /// colours wherever it starts on the grid of such blocks.
    pub(super) const fn block(&self) -> usize {
        match self {
            Self::Bayer(_) => 2,
            Self::XTrans(_) => 3,
        }
    }
}

fn rows<const N: usize>(colours: &[u8]) -> Option<[[u8; N]; N]> {
    colours.as_chunks::<N>().0.try_into().ok()
}

fn moved<const N: usize>(rows: [[u8; N]; N], (left, top): (usize, usize)) -> [[u8; N]; N] {
    let mut rows = rows;
    rows.rotate_left(top % N);
    rows.map(|mut row| {
        row.rotate_left(left % N);
        row
    })
}

#[cfg(test)]
pub(super) mod tests;
