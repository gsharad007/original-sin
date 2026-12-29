//! What a compressed reading is off by from what is foretold of it, in as
//! many bits as others in the same kind of place took before.

use super::super::super::bits::Reader;

/// Kinds of place, by how the lines change around it.
const KINDS: usize = 41;
/// The changes at which the kind goes a step up.
const STEPS: [u32; 4] = [1, 0x12, 0x43, 0x114];
/// Counts are halved when they reach this.
const MOST_COUNTED: u32 = 0x40;
/// No more noughts than this are counted.
const LONGEST: u32 = 64;

/// Where what each reading is off by comes from: a file, or for tests the
/// readings that are to be put in one.
pub(super) trait Source {
    /// The code for the reading at this line and column.
    fn next(&mut self, place: (usize, usize), foretold: Foretold) -> u32;
}

/// What a reading is thought to be: its value, whether what it is off by
/// is counted down from there, how many bits it has, and how many what it
/// is off by is thought to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Foretold {
    pub value: i32,
    pub falling: bool,
    pub depth: u32,
    pub size: u32,
}

impl Source for Reader<'_> {
    fn next(&mut self, _: (usize, usize), foretold: Foretold) -> u32 {
        let noughts = self.noughts(LONGEST);
        if noughts < foretold.whole() {
            noughts << foretold.size | self.bits(foretold.size)
        } else {
            self.bits(foretold.depth) + 1
        }
    }
}

impl Foretold {
    /// So many noughts say the code follows whole.
    pub(super) const fn whole(self) -> u32 {
        self.depth * 3 - 1
    }

    /// The reading with this code, and how far off it was: even codes are
    /// steps on from what was foretold, odd ones back, past either end
    /// round to the other.
    fn with(self, code: u32) -> (u16, u32) {
        let half = (code / 2).cast_signed();
        let step = if code % 2 == 1 { -1 - half } else { half };
        let value = self.value + if self.falling { -step } else { step };
        let value = value.rem_euclid(1 << self.depth);
        (u16::try_from(value).unwrap_or(u16::MAX), step.unsigned_abs())
    }
}

/// A reading to come: its place, what it is foretold to be, and the two
/// changes around it that tell its kind of place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Guess {
    pub place: (usize, usize),
    pub value: i32,
    pub changes: [i32; 2],
}

/// How the differences in one kind of place have run: their sum, and how
/// many there were; both are halved now and then.
#[derive(Clone, Copy, Debug)]
struct Pace {
    sum: u32,
    count: u32,
}

impl Pace {
    /// How many bits the next difference is thought to take.
    fn size(self) -> u32 {
        (0..15).find(|&size| self.count << size >= self.sum).unwrap_or(15)
    }

    const fn add(&mut self, step: u32) {
        self.sum += step;
        if self.count == MOST_COUNTED {
            (self.sum, self.count) = (self.sum / 2, self.count / 2);
        }
        self.count += 1;
    }
}

/// The paces of every kind of place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Paces {
    kinds: [Pace; KINDS],
    depth: u32,
}

impl Paces {
    pub(super) fn new(depth: u32) -> Self {
        let first = Pace { sum: (((1 << depth) + 0x20) >> 6).max(2), count: 1 };
        Self { kinds: [first; KINDS], depth }
    }

    /// The guessed reading, by its code; and its kind's pace is kept up.
    pub(super) fn reading(&mut self, source: &mut impl Source, guess: Guess) -> u16 {
        let (kind, depth) = (kind(guess.changes), self.depth);
        let at = usize::try_from(kind.unsigned_abs()).unwrap_or_default();
        let Some(pace) = self.kinds.get_mut(at) else { return 0 };
        let foretold = Foretold { value: guess.value, falling: kind < 0, depth, size: pace.size() };
        let (reading, step) = foretold.with(source.next(guess.place, foretold));
        pace.add(step);
        reading
    }
}

/// What kind of place it is, by two changes around it; below nought when
/// they fall.
fn kind([first, second]: [i32; 2]) -> i32 {
    let step = |change: i32| {
        let size = STEPS.iter().filter(|&&step| change.unsigned_abs() >= step).count();
        i32::try_from(size).unwrap_or_default() * change.signum()
    };
    step(first) * 9 + step(second)
}

#[cfg(test)]
mod tests;
