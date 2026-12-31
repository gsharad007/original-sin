//! The slowest of the frequencies that blocks of eight by eight pixels are
//! kept as, read from the file, and all others passed over.

use sin_cast::SaturatingFrom;
use sin_raw::coded::{Reader, Table, extended};

use super::header::Part;

/// The slowest four frequencies either way, row by row.
pub(super) type Slowest = [i32; 16];
/// Where the frequencies of a block lie among the [`Slowest`], in the
/// file's order, as far as the last that does; 16 for the others.
const PLACES: [usize; 25] =
    [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 16, 13, 10, 7, 16, 16, 16, 11, 14, 16, 16, 16, 16, 16, 15];
/// How many of the frequencies, in the file's order, blocks of one and of two
/// pixels across are made from.
const WANTED: [usize; 2] = [1, 5];
/// How many bits are looked at together to pass over what is not wanted.
const GLANCE: u32 = 12;
/// The end of a block, among the steps that some codes are along it.
const END: u8 = 0x80;

/// How the blocks of one colour are coded.
pub(super) struct Coded {
    level: Table,
    detail: Table,
    /// What to scale each frequency by that is wanted, in the file's order.
    steps: Vec<i32>,
    /// For each [`GLANCE`], how many bits its whole codes take and how far
    /// along a block they are.
    glances: Vec<(u8, u8)>,
}

impl Coded {
    /// For blocks of `scale` pixels across.
    pub(super) fn new(part: &Part, scale: usize) -> Self {
        let wanted = WANTED.get(scale / 2).copied().unwrap_or(PLACES.len());
        let (level, detail) = (part.level.clone(), part.detail.clone());
        let glances = (0..1 << GLANCE).map(|bits| glance(&detail, bits)).collect();
        let steps = part.steps.iter().take(wanted).map(|&step| i32::from(step)).collect();
        Self { level, detail, steps, glances }
    }

    /// The next block, whose level is kept as how far it is from the last.
    pub(super) fn block(&self, bits: &mut Reader<'_>, level: &mut i16) -> Option<Slowest> {
        let (ahead, mut found) = (bits.ahead(), [0; 16]);
        let (length, size) = self.level.first(ahead).filter(|&(_, size)| size <= 11)?;
        let size = u32::from(size);
        bits.pass(length + size);
        *level = level.wrapping_add(i16::saturating_from(extended(ahead << length, size)));
        found[0] = i32::from(*level) * self.steps.first()?;
        self.details(bits, &mut found)?;
        Some(found)
    }

    /// Reads the details that are wanted, and passes the others.
    fn details(&self, bits: &mut Reader<'_>, found: &mut Slowest) -> Option<()> {
        let mut at = 1;
        while self.steps.get(at).is_some() {
            let (run, value, is_end) = self.next(bits)?;
            self.put(found, (at + run, value));
            at = reached(is_end, at + run + 1);
        }
        self.passed(bits, at)
    }

    /// Puts the detail at one frequency in its place, if it has one.
    #[inline]
    fn put(&self, found: &mut Slowest, (at, value): (usize, i32)) {
        let place = PLACES.get(at).and_then(|&place| found.get_mut(place));
        if let (Some(slot), Some(step)) = (place, self.steps.get(at)) {
            *slot = value * step;
        }
    }

    /// The next detail: how many noughts come before it, what it is, and
    /// whether it is none but the end of the block.
    #[inline]
    fn next(&self, bits: &mut Reader<'_>) -> Option<(usize, i32, bool)> {
        let ahead = bits.ahead();
        let (length, symbol) = self.detail.first(ahead)?;
        let (run, size) = parts(symbol)?;
        let size = u32::from(size);
        bits.pass(length + size);
        Some((usize::from(run), extended(ahead << length, size), symbol == 0))
    }

    /// Passes the rest of a block from frequency `at` on.
    fn passed(&self, bits: &mut Reader<'_>, mut at: usize) -> Option<()> {
        while at < 64 {
            at = self.glanced(bits, at).or_else(|| self.stepped(bits, at))?;
        }
        (at == 64).then_some(())
    }

    /// Passes one code, and tells how far along the block that is.
    fn stepped(&self, bits: &mut Reader<'_>, at: usize) -> Option<usize> {
        let (run, _, is_end) = self.next(bits)?;
        Some(reached(is_end, at + run + 1))
    }

    /// Passes all the codes one glance holds, unless they go past the end
    /// of the block, and tells how far along it that is.
    #[inline]
    fn glanced(&self, bits: &mut Reader<'_>, at: usize) -> Option<usize> {
        let glance = self.glances.get(usize::saturating_from(bits.ahead() >> (32 - GLANCE)));
        let (length, along) = glance.copied().unwrap_or_default();
        let (is_end, steps) = (along >= END, usize::from(along % END));
        let is_whole = length > 0 && at + steps + usize::from(is_end) <= 64;
        bits.pass(if is_whole { u32::from(length) } else { 0 });
        is_whole.then_some(reached(is_end, at + steps))
    }
}

/// How far along a block its reading is, which the end of it ends.
const fn reached(is_end: bool, at: usize) -> usize {
    if is_end { 64 } else { at }
}

/// How many noughts come before a detail, and how many bits it has, unless
/// its code is one that only other kinds of JPEG use.
#[inline]
const fn parts(symbol: u8) -> Option<(u8, u8)> {
    let (run, size) = (symbol >> 4, symbol & 15);
    if size > 0 || run == 0 || run == 15 { Some((run, size)) } else { None }
}

/// How many bits the whole codes take that these begin with, and how far
/// along a block they are, with [`END`] if they end it.
fn glance(detail: &Table, bits: u32) -> (u8, u8) {
    let (ahead, mut taken, mut along) = (bits << (32 - GLANCE), 0, 0);
    while along < END
        && let Some((next, steps)) = whole(detail, ahead, taken)
        && (steps == END || along + steps < END)
    {
        (taken, along) = (next, along + steps);
    }
    (u8::saturating_from(taken), along)
}

/// The code after so many bits of a glance, if that holds all of it: how
/// many bits are taken then, and how far along a block it goes, which is
/// [`END`] for the end of one.
fn whole(detail: &Table, ahead: u32, taken: u32) -> Option<(u32, u8)> {
    let (length, symbol) = detail.first(ahead << taken)?;
    let (run, size) = parts(symbol)?;
    let next = taken + length + u32::from(size);
    (next <= GLANCE).then_some((next, if symbol == 0 { END } else { run + 1 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes for a detail of one bit, the end of a block, a detail of two
    /// bits after a nought, sixteen noughts and a code JPEG has no use for.
    fn detail() -> Table {
        Table::new(&[1, 1, 1, 1, 1], &[0x01, 0x00, 0x12, 0xF0, 0x20]).expect("a table")
    }

    #[test]
    fn a_glance_holds_whole_codes_up_to_the_end_of_a_block() {
        let glances = [
            // WHY: six details of one bit, each a code of one and a bit of its own
            (0b0101_0101_0101, (12, 6)),
            (0b0110_1111_1111, (4, 1 + END)),
            (0b1101_1101_1111, (7, 2 + END)),
            // WHY: the second code of two bits has not all of them
            (0b1101_1111_0110, (9, 18)),
            (0b0111_1101_0101, (2, 1)),
            (0b1111_1000_0000, (0, 0)),
            (0b1001_0101_0101, (2, END)),
        ];
        for (bits, expected) in glances {
            assert_eq!(glance(&detail(), bits), expected, "{bits:012b}");
        }
        let sixteens = Table::new(&[1], &[0xF0]).expect("a table");
        assert_eq!(glance(&sixteens, 0), (7, 112), "an eighth would be taken for the end");
    }

    #[test]
    fn whole_glances_are_passed_unless_they_leave_the_block() {
        let (level, detail) = (detail(), detail());
        let glances = (0..1 << GLANCE).map(|bits| glance(&detail, bits)).collect();
        let coded = Coded { level, detail, steps: vec![1], glances };
        let mut bits = Reader::new(&[0b0101_0101, 0b0101_1000]);
        assert_eq!(coded.glanced(&mut bits, 59), None, "six more leave it");
        assert_eq!(coded.glanced(&mut bits, 58), Some(64));
        assert_eq!(coded.glanced(&mut bits, 63), Some(64), "its end is no step");
    }
}
