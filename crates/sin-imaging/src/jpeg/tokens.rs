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
        let symbol = run << 4 | size;
        // WHY: a level below nought is written one less, so that its first bit is nought
        let bits = level.wrapping_add(level >> 31).cast_unsigned() & ((1 << size) - 1);
        self.pieces.push(bits << 16 | code << 8 | symbol);
        let counts = self.counts.as_flattened_mut();
        if let Some(count) = counts.get_mut(usize::saturating_from(code << 8 | symbol)) {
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
        let row = bits.fold(0_u32, |row, (level, bit)| if *level == 0 { row } else { row | bit });
        found << 8 | u64::from(row)
    })
}
