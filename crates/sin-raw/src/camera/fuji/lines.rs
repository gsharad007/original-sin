//! The lines six rows are gathered in, and what a place in one is foretold
//! to be from those around it.

use super::super::super::filter::Pattern;
use super::codes::Guess;

/// Rows decoded together.
pub(super) const ROWS: usize = 6;
/// Lines kept: for each colour the last two of the rows before, then its
/// own, which start at these.
pub(super) const LINES: usize = 18;
pub(super) const RED: usize = 2;
pub(super) const GREEN: usize = 7;
pub(super) const BLUE: usize = 15;

/// Which even places of a line are coded; the rest are as foretold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coded {
    All,
    None,
    /// The first, third and so on of the even places, or those between.
    Firsts,
    Seconds,
}

impl Coded {
    pub(super) const fn at(self, place: usize) -> bool {
        match self {
            Self::All => true,
            Self::None => false,
            Self::Firsts => place.is_multiple_of(4),
            Self::Seconds => place % 4 == 2,
        }
    }
}

/// A line, and which of its even places X-Trans has.
pub(super) type Line = (usize, Coded);

/// The lines decoded in pairs, in order.
pub(super) const PAIRS: [[Line; 2]; ROWS] = [
    [(RED, Coded::None), (GREEN, Coded::All)],
    [(GREEN + 1, Coded::All), (BLUE, Coded::None)],
    [(RED + 1, Coded::Seconds), (GREEN + 2, Coded::None)],
    [(GREEN + 3, Coded::All), (BLUE + 1, Coded::Firsts)],
    [(RED + 2, Coded::Firsts), (GREEN + 4, Coded::All)],
    [(GREEN + 5, Coded::None), (BLUE + 2, Coded::Seconds)],
];

/// The lines, each with a place more at either end.
pub(super) struct Lines {
    pub long: usize,
    readings: Vec<u16>,
}

impl Lines {
    pub(super) fn new(long: usize) -> Self {
        Self { long, readings: vec![0; LINES * (long + 2)] }
    }

    pub(super) fn at(&self, (line, column): (usize, usize)) -> u16 {
        self.readings.get(line * (self.long + 2) + column).copied().unwrap_or_default()
    }

    pub(super) fn set(&mut self, (line, column): (usize, usize), value: u16) {
        let at = line * (self.long + 2) + column;
        self.readings.get_mut(at).into_iter().for_each(|slot| *slot = value);
    }

    /// Fills the places at either end of a line from the line above.
    pub(super) fn close(&mut self, line: usize) {
        for (from, to) in [(1, 0), (self.long, self.long + 1)] {
            self.set((line, to), self.at((line - 1, from)));
        }
    }

    /// The last two lines of each colour become those above the next.
    pub(super) fn move_up(&mut self) {
        let long = self.long + 2;
        for (from, to) in [(RED + 1, RED - 2), (GREEN + 4, GREEN - 2), (BLUE + 1, BLUE - 2)] {
            self.readings.copy_within(from * long..(from + 2) * long, to * long);
        }
    }

    /// An even place, foretold from the readings above it.
    pub(super) fn even(&self, place: (usize, usize)) -> Guess {
        let (up, left, right) = self.above(place);
        let higher = i32::from(self.at((place.0 - 2, place.1)));
        let value = (level([left, right, higher], up) + higher + 2 * up) >> 2;
        Guess { place, value, changes: [up - higher, left - up] }
    }

    /// An odd place, foretold to lie between those beside it, and nearer
    /// the one above where that stands out from its own.
    pub(super) fn odd(&self, place: (usize, usize)) -> Guess {
        let (up, left, right) = self.above(place);
        let beside = |column: usize| i32::from(self.at((place.0, column)));
        let (before, after) = (beside(place.1 - 1), beside(place.1 + 1));
        let peak = (up - left).signum() * (up - right).signum() > 0;
        let value = if peak { (before + after + 2 * up) >> 2 } else { (before + after) >> 1 };
        Guess { place, value, changes: [up - left, left - before] }
    }

    /// The reading above a place, and those to its left and right.
    fn above(&self, (line, column): (usize, usize)) -> (i32, i32, i32) {
        let above = |column: usize| i32::from(self.at((line - 1, column)));
        (above(column), above(column - 1), above(column + 1))
    }
}

/// What goes with the reading two above to make two of the three around
/// `up`, whichever is farthest from it left out.
fn level([left, right, higher]: [i32; 3], up: i32) -> i32 {
    let [a, b, c] = [left, right, higher].map(|value| value.abs_diff(up));
    match () {
        () if a > c && a > b => right,
        () if b > a && b > c => left,
        () => left + right - higher,
    }
}

/// The line a reading's colour is gathered in, and its column there.
pub(super) fn place(pattern: &Pattern, (x, y): (usize, usize)) -> (usize, usize) {
    let line = [RED + y / 2, GREEN + y, BLUE + y / 2].get(pattern.colour(x, y)).copied();
    let column = if pattern.block() == 3 { x / 3 * 2 + (x % 3).min(1) } else { x / 2 };
    (line.unwrap_or_default(), column + 1)
}

#[cfg(test)]
mod tests;
