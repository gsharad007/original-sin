//! One strip of compressed readings, six rows at a time. The rows' reds,
//! greens and blues are gathered into lines of their own: three of red,
//! six of green and three of blue. Every reading is foretold from the
//! lines above and, at every other place, from its neighbours too, and
//! what it is off by is coded. Where X-Trans has no reading for a place
//! in a line, what was foretold stands.

use super::super::super::filter::Pattern;
use super::codes::{Guess, Paces, Source};
use super::lines::{Line, Lines, PAIRS, ROWS, place};

/// How far the even places run ahead of the odd ones between them.
const AHEAD: usize = 8;

/// A strip being decoded.
pub(super) struct Strip<'a, S> {
    source: S,
    pattern: &'a Pattern,
    across: usize,
    lines: Lines,
    /// For the even and the odd places of each of three pairs of lines.
    paces: [[Paces; 2]; 3],
}

/// A pair of lines, and which of the three paces it goes by.
type Turn = ([Line; 2], usize);

impl<'a, S: Source> Strip<'a, S> {
    pub(super) fn new(source: S, (across, depth): (usize, u32), pattern: &'a Pattern) -> Self {
        let long = if pattern.block() == 3 { across / 3 * 2 } else { across / 2 };
        let paces = [[Paces::new(depth); 2]; 3];
        Self { source, pattern, across, lines: Lines::new(long), paces }
    }

    /// The strip's rows, one after another.
    pub(super) fn rows(mut self, height: usize) -> Vec<u16> {
        let mut out = Vec::with_capacity(self.across * height);
        for _ in 0..height / ROWS {
            self.decode();
            let places = (0..ROWS).flat_map(|y| (0..self.across).map(move |x| (x, y)));
            out.extend(places.map(|at| self.lines.at(place(self.pattern, at))));
            self.lines.move_up();
        }
        out
    }

    /// The next six rows' lines.
    fn decode(&mut self) {
        let long = self.lines.long;
        for (index, pair) in PAIRS.into_iter().enumerate() {
            pair.map(|(line, _)| line).into_iter().for_each(|line| self.lines.close(line));
            let places = (0..long + AHEAD).step_by(2);
            places.for_each(|at| self.step((pair, index % 3), at, long));
        }
    }

    /// Both lines' even places at `at`, while there are any, and their
    /// odd ones as far behind.
    fn step(&mut self, turn: Turn, at: usize, long: usize) {
        if at < long {
            self.evens(turn, at);
        }
        if (AHEAD..long + AHEAD - 1).contains(&at) {
            self.odds(turn, at - AHEAD);
        }
    }

    fn evens(&mut self, (pair, turn): Turn, at: usize) {
        for (line, coded) in pair {
            let coded = coded.at(at) || self.pattern.block() == 2;
            self.put(self.lines.even((line, at + 1)), coded.then_some((turn, 0)));
        }
    }

    fn odds(&mut self, (pair, turn): Turn, at: usize) {
        for (line, _) in pair {
            self.put(self.lines.odd((line, at + 2)), Some((turn, 1)));
        }
    }

    /// Puts the guessed reading in its place, right where it is coded.
    fn put(&mut self, guess: Guess, pace: Option<(usize, usize)>) {
        let paces = pace.and_then(|(turn, odd)| self.paces.get_mut(turn)?.get_mut(odd));
        let value = match paces {
            Some(paces) => paces.reading(&mut self.source, guess),
            None => u16::try_from(guess.value).unwrap_or_default(),
        };
        self.lines.set(guess.place, value);
    }
}

#[cfg(test)]
pub(super) mod tests;
