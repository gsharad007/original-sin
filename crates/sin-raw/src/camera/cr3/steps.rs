//! How coarsely a band's numbers were kept: each is a count of steps, and
//! the steps are given by a number, six of which double them.

use sin_cast::SaturatingFrom;

use super::super::super::bits::Reader;
use super::codes::{Codes, Limits, Size, signed};
use super::lines::{Kind, Lines};

/// The steps' codes are short.
const LIMITS: Limits = Limits { noughts: 23, whole: 8, size: 7 };
/// Six steps from one power of two to the next, as 64ths.
const SIXTHS: [i32; 6] = [0x28, 0x2d, 0x33, 0x39, 0x40, 0x48];
/// The numbers in the file are so much lower.
const FROM: i32 = 4;
/// No step is wider than this.
const WIDEST: i64 = 0x0016_8000;
/// A number of steps goes for this many places of the plane across; each
/// row of them for two rows.
const ACROSS: usize = 8;

/// The step a number stands for.
pub(super) fn step(number: i32) -> i32 {
    let number = number.clamp(0, 96);
    let sixth = usize::try_from(number % 6).ok().and_then(|at| SIXTHS.get(at)).copied();
    let sixth = i64::from(sixth.unwrap_or_default());
    i32::try_from(sixth << (number / 6) >> 6).unwrap_or(i32::MAX)
}

/// A tile's steps, for each level from its smallest bands to its largest.
pub(super) struct Steps {
    /// How many there are across.
    across: usize,
    levels: Vec<Vec<i32>>,
}

impl Steps {
    /// Reads them for planes of this size, halved so many times; none if
    /// the tile has none.
    pub(super) fn read(data: &[u8], size: (usize, usize), levels: u32) -> Option<Self> {
        let (across, down) = (size.0.div_ceil(ACROSS), size.1.div_ceil(2));
        let mut lines = Lines::new(Codes::new(data), LIMITS, (Kind::Unrun, across));
        let mut numbers = Vec::with_capacity(across * down);
        (0..down)
            .for_each(|_| numbers.extend(lines.next().iter().map(|&number| from_file(number))));
        let levels = (0..levels).rev().map(|halvings| merged(&numbers, across, halvings));
        (!data.is_empty()).then(|| Self { across, levels: levels.collect() })
    }

    /// Those for a row of a level's bands, each for so many numbers: the
    /// largest bands are half the plane across, and each level half again.
    fn row(&self, level: usize, y: usize) -> (&[i32], usize) {
        let row = self.levels.get(level).and_then(|rows| rows.chunks(self.across).nth(y));
        (row.unwrap_or_default(), ACROSS >> (self.levels.len() - level).min(3))
    }
}

const fn from_file(number: i32) -> i32 {
    number.saturating_add(FROM)
}

/// The steps for rows that each stand for two of the file's, or four, by
/// how often they are halved: their numbers' mean, the last row standing
/// in for those past the end.
fn merged(numbers: &[i32], across: usize, halvings: u32) -> Vec<i32> {
    let (rows, down) = (1 << halvings, numbers.len() / across);
    let number = |x: usize, y: usize| numbers.get(y.min(down - 1) * across + x);
    let known = |x: usize, y: usize| number(x, y).copied().map(i64::from);
    let sum = |x: usize, y: usize| (y..y + rows).filter_map(|y| known(x, y)).sum::<i64>();
    let places = (0..down).step_by(rows).flat_map(|y| (0..across).map(move |x| (x, y)));
    places.map(|(x, y)| step(i32::saturating_from(sum(x, y) / (1 << halvings)))).collect()
}

/// How a band's steps are given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// By a number of its own, which every line may change.
    Own { start: i32, changing: bool },
    /// By the tile's steps, times so many eighths, and so much more.
    Shared { times: i64, plus: u32 },
}

impl Step {
    /// How wide the step is, where the tile's is so wide.
    fn width(self, shared: i32) -> i32 {
        match self {
            Self::Own { start, .. } => step(start),
            Self::Shared { times, plus } => {
                let width = i64::from(plus) + ((i64::from(shared) * times) >> 3);
                i32::try_from(width.clamp(1, WIDEST)).unwrap_or(1)
            }
        }
    }
}

/// A band's steps as its lines are read.
pub(super) struct Stepped<'a> {
    step: Step,
    /// The tile's steps, and the band's level.
    shared: Option<(&'a Steps, usize)>,
    size: Size,
}

impl<'a> Stepped<'a> {
    pub(super) const fn new(step: Step, shared: Option<(&'a Steps, usize)>) -> Self {
        Self { step, shared, size: Size::new(LIMITS) }
    }

    /// Takes in the change of step that may come before a line.
    pub(super) fn change(&mut self, bits: &mut Reader<'_>) {
        if let Step::Own { start, changing: true } = &mut self.step {
            let code = self.size.code(bits);
            *start = start.saturating_add(signed(code));
            self.size.learn(code);
        }
    }

    /// Makes a line's numbers, which count steps, so many steps.
    pub(super) fn times(&self, y: usize, line: &mut [i32]) {
        let whole = (&[0][..], usize::MAX);
        let (steps, each) = self.shared.map_or(whole, |(steps, level)| steps.row(level, y));
        let counts = line.chunks_mut(each).zip(steps).flat_map(|(counts, &shared)| {
            let width = self.step.width(shared);
            counts.iter_mut().map(move |count| (count, width))
        });
        for (count, width) in counts {
            *count = count.wrapping_mul(width);
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
