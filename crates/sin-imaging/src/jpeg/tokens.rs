//! What is left to write of the frequencies, before the codes for it are
//! chosen.

use sin_cast::SaturatingFrom;

/// What is written of a band: each piece's symbol in the low byte, above it
/// which of the four codes it is written in, and in the upper half the bits
/// that follow the symbol.
pub(super) struct Tokens {
    pub(super) pieces: Vec<u32>,
    /// How often each symbol is written in each code.
    pub(super) counts: [[u32; 256]; 4],
    /// The mean brightness, blue and red of the last square.
    before: [i32; 3],
}

impl Tokens {
    pub(super) fn with_room_for(count: usize) -> Self {
        Self { pieces: Vec::with_capacity(count), counts: [[0; 256]; 4], before: [0; 3] }
    }

    /// Adds a square of the brightness, the blue or the red.
    pub(super) fn add(&mut self, part: usize, levels: &[i32; 64]) {
        let code = if part == 0 { 0 } else { 2 };
        let mean = levels.first().copied().unwrap_or_default();
        let before = self.before.get_mut(part).map_or(0, |before| std::mem::replace(before, mean));
        self.push(code, (0, mean - before));
        let mut left = found(levels) & !1;
        let mut last = 0;
        while left != 0 {
            let at = left.trailing_zeros();
            let level = levels.get(usize::saturating_from(at)).copied().unwrap_or_default();
            self.after(at - last - 1, (code + 1, level));
            last = at;
            left &= left - 1;
        }
        if last < 63 {
            self.push(code + 1, (0, 0));
        }
    }

    /// Adds a level after however many noughts; every sixteen of them have a
    /// symbol of their own.
    #[inline]
    fn after(&mut self, noughts: u32, (code, level): (u32, i32)) {
        for _ in 0..noughts / 16 {
            self.push(code, (15, 0));
        }
        self.push(code, (noughts % 16, level));
    }

    /// Adds a level after a run of `run` noughts: its symbol says how many
    /// noughts and how many bits, and the bits follow.
    #[inline]
    fn push(&mut self, code: u32, (run, level): (u32, i32)) {
        let size = 32 - level.unsigned_abs().leading_zeros();
        let place = (code << 8) + (run << 4) + size;
        // WHY: a level below nought is written one less, so that its first bit is nought
        let bits = level.wrapping_add(level >> 31).cast_unsigned() & ((1 << size) - 1);
        self.pieces.push((bits << 16) + place);
        let counts = self.counts.as_flattened_mut();
        if let Some(count) = counts.get_mut(usize::saturating_from(place)) {
            *count = count.wrapping_add(1);
        }
    }
}

/// Which levels are not nought, a bit each from the lowest.
#[inline]
fn found(levels: &[i32; 64]) -> u64 {
    let rows = levels.as_chunks::<8>().0.iter().rev();
    rows.fold(0, |found, row| {
        let bits = row.iter().zip([1, 2, 4, 8, 16, 32, 64, 128]);
        let row = bits.fold(0_u32, |row, (level, bit)| if *level == 0 { row } else { row + bit });
        (found << 8) + u64::from(row)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn piece(code: u32, (run, size): (u32, u32), bits: u32) -> u32 {
        (bits << 16) + (code << 8) + (run << 4) + size
    }

    #[test]
    fn a_square_is_written_as_its_mean_then_runs_of_noughts_and_what_ends_them() {
        let mut levels = [0; 64];
        (levels[0], levels[1], levels[4], levels[37]) = (5, 1, -3, 200);
        let mut tokens = Tokens::with_room_for(0);
        tokens.add(0, &levels);
        let sixteen = piece(1, (15, 0), 0);
        let brightness = [
            piece(0, (0, 3), 5),
            piece(1, (0, 1), 1),
            piece(1, (2, 2), 0),
            sixteen,
            sixteen,
            piece(1, (0, 8), 200),
            piece(1, (0, 0), 0),
        ];
        assert_eq!(tokens.pieces, brightness);
        assert_eq!((tokens.counts[1][0xF0], tokens.counts[1][8], tokens.counts[0][3]), (2, 1, 1));
        assert_eq!(tokens.counts.as_flattened().iter().sum::<u32>(), 7);
    }

    #[test]
    fn a_mean_is_told_by_how_far_it_is_from_the_last_of_its_kind() {
        let mean = |mean| std::array::from_fn(|at| if at == 0 { mean } else { 0 });
        let mut tokens = Tokens::with_room_for(0);
        for (part, level) in [(0, 9), (1, -9), (2, 1), (0, 7), (1, -9), (2, 3)] {
            tokens.add(part, &mean(level));
        }
        let means: Vec<u32> = tokens.pieces.into_iter().step_by(2).collect();
        let (one, four, two) = ((0, 1), (0, 4), (0, 2));
        let bright = [piece(0, four, 9), piece(0, two, 1)];
        let blue = [piece(2, four, 6), piece(2, (0, 0), 0)];
        let red = [piece(2, one, 1), piece(2, two, 2)];
        assert_eq!(means, [bright[0], blue[0], red[0], bright[1], blue[1], red[1]]);
    }

    #[test]
    fn a_square_without_a_last_nought_needs_no_end() {
        let mut levels = [0; 64];
        levels[63] = 1;
        let mut tokens = Tokens::with_room_for(0);
        tokens.add(1, &levels);
        let sixteen = piece(3, (15, 0), 0);
        let written = [piece(2, (0, 0), 0), sixteen, sixteen, sixteen, piece(3, (14, 1), 1)];
        assert_eq!(tokens.pieces, written);
    }
}
