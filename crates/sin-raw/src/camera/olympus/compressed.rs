//! Olympus's compression: each reading is predicted from those of its
//! colour to the left, above and above left, and the difference is kept
//! in as many bits as the ones before it in the row seem to need.

use super::super::super::bits::Reader;

/// Bytes before the readings.
const START: usize = 7;
/// So many noughts say the rest of the number follows in full.
const MOST_NOUGHTS: u32 = 12;

pub(super) fn read(data: &[u8], (width, height): (usize, usize)) -> Option<Vec<u16>> {
    let count = width.checked_mul(height)?;
    // WHY: every reading takes four bits at least
    (data.len().saturating_mul(2) >= count && width > 2).then_some(())?;
    let mut bits = Reader::new(data.get(START..)?);
    let mut out = Vec::with_capacity(count);
    for _ in 0..height {
        row(&mut bits, width, &mut out)?;
    }
    Some(out)
}

fn row(bits: &mut Reader<'_>, width: usize, out: &mut Vec<u16>) -> Option<()> {
    let mut pace = [Pace::default(); 2];
    for column in 0..width {
        let difference = pace.get_mut(column % 2)?.difference(bits);
        let value = predicted(out, column, width) + difference;
        out.push(u16::try_from(value).ok().filter(|&value| value < 1 << MOST_NOUGHTS)?);
    }
    Some(())
}

/// What the readings of one colour in the row so far were like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Pace {
    /// How big the last difference was.
    last: u32,
    /// Which way they lean.
    lean: i32,
    /// How many small ones came in a row.
    small: u32,
}

impl Pace {
    /// How many bits the low part of the next difference takes.
    pub(super) const fn width(self) -> u32 {
        let spare = if self.small < 3 { 2 } else { 0 };
        let size = (32 - self.last.leading_zeros()).saturating_sub(spare);
        if size > 2 + spare { size } else { 2 + spare }
    }

    fn difference(&mut self, bits: &mut Reader<'_>) -> i32 {
        let width = self.width();
        let head = bits.bits(3).cast_signed();
        let noughts = bits.noughts(MOST_NOUGHTS);
        let high = if noughts == MOST_NOUGHTS { bits.bits(16 - width) >> 1 } else { noughts };
        let size = high << width | bits.bits(width);
        self.after(size, head >> 2) << 2 | head & 3
    }

    /// The difference of this size, above what went before when `below`
    /// is nought; and what comes next is judged by it.
    pub(super) const fn after(&mut self, size: u32, below: i32) -> i32 {
        let difference = (size.cast_signed() ^ -below) + self.lean;
        self.last = size;
        self.lean = (difference * 3 + self.lean) >> 5;
        self.small = if size > 16 { 0 } else { self.small + 1 };
        difference
    }
}

/// What the next reading should be, by those of its colour two before it
/// and two rows up.
pub(super) fn predicted(out: &[u16], column: usize, width: usize) -> i32 {
    let back = |places: usize| out.iter().nth_back(places - 1).map(|&value| i32::from(value));
    let left = back(2).filter(|_| column >= 2);
    match (left, back(width * 2), back(width * 2 + 2)) {
        (Some(left), Some(up), Some(corner)) => blended(left, up, corner),
        (left, up, _) => left.or(up).unwrap_or(0),
    }
}

/// Along the slope between the three when the corner lies between the
/// others, else whichever of the two is farther from the corner.
const fn blended(left: i32, up: i32, corner: i32) -> i32 {
    let (across, down) = (left - corner, up - corner);
    let steep = across.abs() > 32 || down.abs() > 32;
    match (across.signum() * down.signum() < 0, steep) {
        (true, true) => left + down,
        (true, false) => (left + up) >> 1,
        _ if across.abs() > down.abs() => left,
        _ => up,
    }
}

#[cfg(test)]
mod tests;
