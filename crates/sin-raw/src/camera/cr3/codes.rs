//! Numbers coded in as few bits as their like took before: how many times
//! a power of two goes into the number, as that many noughts and a one,
//! then what is left over. A run of the same number is counted instead.

use super::super::super::bits::Reader;

/// What a stream of codes keeps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Limits {
    /// So many noughts say the code follows whole,
    pub noughts: u32,
    /// in this many bits.
    pub whole: u32,
    /// No more bits than this are left over.
    pub size: u32,
}

/// No more noughts than this are counted.
const LONGEST: u32 = 64;

/// How many bits a run's length takes, by how long the runs have been.
const RUNS: [u32; 32] = [
    0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 9, 10, 11, 12, 13,
    14, 15,
];

/// How many bits the next code is thought to leave over, judged by those
/// before it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Size {
    pub bits: u32,
    limits: Limits,
}

impl Size {
    pub(super) const fn new(limits: Limits) -> Self {
        Self { bits: 0, limits }
    }

    pub(super) fn code(self, bits: &mut Reader<'_>) -> u32 {
        let noughts = bits.noughts(LONGEST);
        if noughts >= self.limits.noughts {
            bits.bits(self.limits.whole)
        } else {
            noughts << self.bits | bits.bits(self.bits)
        }
    }

    /// Fits the size to a code just read.
    pub(super) fn learn(&mut self, code: u32) {
        self.bits = grown(self.bits, code).min(self.limits.size);
    }

    /// Fits the size to a code just read, where the one above to the
    /// right took so many bits: well more than this one, and it grows by
    /// one instead of keeping to the limit.
    pub(super) fn learn_beside(&mut self, code: u32, above: u32) {
        let bits = grown(self.bits, code);
        self.bits = if above > bits + 1 { bits + 1 } else { bits.min(self.limits.size) };
    }
}

/// Where a line's codes come from: a file, or for tests the numbers that
/// are to be put in one.
pub(super) trait Source {
    /// The next number's code. The number is thought to be so much, and
    /// after a run its code is so much less.
    fn code(&mut self, size: Size, thought: (i32, u32)) -> u32;

    /// How many times `value`, the number before, comes again, up to
    /// `most`.
    fn run(&mut self, value: i32, most: usize) -> usize;
}

/// Codes read in turn.
pub(super) struct Codes<'a> {
    pub bits: Reader<'a>,
    /// How long runs have been, as a place in `RUNS`.
    long: usize,
}

impl<'a> Codes<'a> {
    pub(super) const fn new(data: &'a [u8]) -> Self {
        Self { bits: Reader::new(data), long: 0 }
    }

    /// The run with what is left over of its length.
    fn last_of(&mut self, run: usize) -> usize {
        let rest = self.bits.bits(left_over(self.long));
        self.long = self.long.saturating_sub(1);
        run + usize::try_from(rest).unwrap_or_default()
    }
}

impl Source for Codes<'_> {
    fn code(&mut self, size: Size, _: (i32, u32)) -> u32 {
        size.code(&mut self.bits)
    }

    fn run(&mut self, _: i32, most: usize) -> usize {
        let mut run = usize::from(self.bits.bits(1) == 1);
        while (1..most).contains(&run) && self.bits.bits(1) == 1 {
            run += 1 << left_over(self.long);
            // WHY: a run cut short by the line's end says nothing of the next
            self.long += usize::from(run <= most && self.long + 1 < RUNS.len());
        }
        if (1..most).contains(&run) { self.last_of(run).min(most) } else { run.min(most) }
    }
}

/// How many bits the last of a run's length takes.
fn left_over(long: usize) -> u32 {
    RUNS.get(long).copied().unwrap_or_default()
}

/// The size after a code of this size: smaller if half of it would have
/// done, larger if it went in several times.
fn grown(size: u32, code: u32) -> u32 {
    let times = code >> size;
    size - u32::from(code < 1 << size >> 1) + u32::from(times > 2) + u32::from(times > 5)
}

/// The number a code stands for: nought, then one below, one above, two
/// below and so on.
pub(super) const fn signed(code: u32) -> i32 {
    let half = (code >> 1).cast_signed();
    if code & 1 == 1 { !half } else { half }
}

#[cfg(test)]
pub(super) mod tests;
