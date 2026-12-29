//! Lines of numbers, each number coded by what it differs from what its
//! neighbours foretell, or, where most are nought, as it is. Where the
//! last number is the same as the two next above, it may come again many
//! times, and then how many is coded.

use super::codes::{Limits, Size, Source, signed};

/// How the numbers of a line are coded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// By what those left of it and above foretell, runs counted.
    Foretold,
    /// The same, with no runs.
    Unrun,
    /// As they are, runs of noughts counted.
    Plain,
}

/// Lines decoded one after another.
pub(super) struct Lines<S> {
    pub codes: S,
    size: Size,
    kind: Kind,
    width: usize,
    /// The line and the one above, with a number more at either end.
    line: Vec<i32>,
    above: Vec<i32>,
    /// How many bits each number above took.
    sizes: Vec<u32>,
    first: bool,
}

impl<S: Source> Lines<S> {
    pub(super) fn new(codes: S, limits: Limits, (kind, width): (Kind, usize)) -> Self {
        let (line, above) = (vec![0; width + 2], vec![0; width + 2]);
        let (size, sizes) = (Size::new(limits), vec![0; width + 1]);
        Self { codes, size, kind, width, line, above, sizes, first: true }
    }

    /// The next line's numbers. It ends with one more than the last, for
    /// the line below to look at.
    pub(super) fn next(&mut self) -> &[i32] {
        std::mem::swap(&mut self.line, &mut self.above);
        self.set(0, if self.kind == Kind::Plain { 0 } else { self.up(1) });
        let mut at = 0;
        while at < self.width {
            at += self.step(at);
        }
        self.end()
    }

    fn end(&mut self) -> &[i32] {
        self.set(self.width + 1, self.at(self.width).wrapping_add(1));
        self.first = false;
        self.line.get(1..=self.width).unwrap_or_default()
    }

    /// A run, if one may start at `at`, and the number after it; gives how
    /// many numbers that was. The last number of a line starts no run.
    fn step(&mut self, at: usize) -> usize {
        let open = at + 1 < self.width && self.still(at);
        let run = if open { self.run(at) } else { 0 };
        match self.kind {
            _ if at + run >= self.width => {}
            Kind::Plain => self.as_is(at + run, u32::from(open)),
            _ => self.beside(at + run, run > 0),
        }
        run + 1
    }

    /// Whether the number before `at` is the same as the two next above,
    /// and may come again.
    fn still(&self, at: usize) -> bool {
        let last = self.at(at);
        let even = last == self.up(at + 1) && last == self.up(at + 2);
        even && (self.kind == Kind::Foretold || self.kind == Kind::Plain && last == 0)
    }

    /// Repeats the number before `at`, and gives how many times.
    fn run(&mut self, at: usize) -> usize {
        let value = self.at(at);
        let run = self.codes.run(value, self.width - at);
        self.line.iter_mut().skip(at + 1).take(run).for_each(|slot| *slot = value);
        self.sizes.iter_mut().skip(at).take(run).for_each(|slot| *slot = 0);
        run
    }

    /// The number at `at`, off from what is foretold: after a run the one
    /// above. The size of the next code is judged by the step above too.
    fn beside(&mut self, at: usize, after_run: bool) {
        let foretold = if after_run { self.up(at + 1) } else { self.middle(at) };
        let code = self.codes.code(self.size, (foretold, 0));
        self.set(at + 1, foretold.wrapping_add(signed(code)));
        let step = self.up(at + 2).abs_diff(self.up(at + 1)).saturating_mul(2);
        let alone = self.first || at + 1 == self.width;
        self.size.learn(if alone { code } else { code.saturating_add(step) >> 1 });
    }

    /// The middle one of the number left, the one above, and where the
    /// slope of the three around leads.
    fn middle(&self, at: usize) -> i32 {
        let (left, above) = (self.at(at), self.up(at + 1));
        let slope = left.wrapping_add(above).wrapping_sub(self.up(at));
        slope.clamp(left.min(above), left.max(above))
    }

    /// The number at `at` as it is. Where a run could have been it is not
    /// nought, so its code is one less.
    fn as_is(&mut self, at: usize, less: u32) {
        let code = self.codes.code(self.size, (0, less));
        self.set(at + 1, signed(code.saturating_add(less)));
        let above = self.sizes.get(at + 1).copied().filter(|_| at + 1 < self.width);
        self.size.learn_beside(code, above.unwrap_or_default());
        self.sizes.get_mut(at).into_iter().for_each(|slot| *slot = self.size.bits);
    }

    fn at(&self, index: usize) -> i32 {
        self.line.get(index).copied().unwrap_or_default()
    }

    fn up(&self, index: usize) -> i32 {
        self.above.get(index).copied().unwrap_or_default()
    }

    fn set(&mut self, index: usize, value: i32) {
        self.line.get_mut(index).into_iter().for_each(|slot| *slot = value);
    }
}

#[cfg(test)]
pub(super) mod tests;
