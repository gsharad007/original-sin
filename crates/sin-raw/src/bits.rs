//! Bits read from sensor data packed end to end, the highest bit of each
//! byte first.

use sin_cast::SaturatingFrom;

/// Reads bits in turn, and noughts past the end of the data.
#[derive(Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    /// The bits read ahead, the next one highest, and how many there are.
    held: u64,
    count: u32,
}

impl<'a> Reader<'a> {
    /// Reads `data` from its start.
    #[must_use]
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0, held: 0, count: 0 }
    }

    /// Holds at least 56 bits.
    #[inline]
    fn fill(&mut self) {
        let eight = self.data.get(self.at..).and_then(<[u8]>::first_chunk::<8>);
        let next = eight.map_or_else(|| self.last(), |eight| u64::from_be_bytes(*eight));
        self.held |= next >> self.count;
        self.at += usize::try_from((63 - self.count) / 8).unwrap_or_default();
        self.count |= 0x38;
    }

    /// The last few bytes of the data, then noughts.
    #[cold]
    fn last(&self) -> u64 {
        let mut eight = [0; 8];
        let rest = self.data.get(self.at..).unwrap_or_default();
        eight.iter_mut().zip(rest).for_each(|(slot, &byte)| *slot = byte);
        u64::from_be_bytes(eight)
    }

    /// The next 32 bits, without passing them.
    #[inline]
    pub fn ahead(&mut self) -> u32 {
        self.fill();
        u32::saturating_from(self.held >> 32)
    }

    /// Whether more bits have been passed than there are.
    #[must_use]
    pub fn is_past_the_end(&self) -> bool {
        let read = self.at.saturating_mul(8);
        read.saturating_sub(usize::saturating_from(self.count)) > self.data.len().saturating_mul(8)
    }

    /// The next `count` bits, up to 32, without passing them.
    pub(super) fn peek(&mut self, count: u32) -> u32 {
        if self.count < 32 {
            self.fill();
        }
        u32::try_from(self.held >> 32 >> (32 - count.min(32))).unwrap_or_default()
    }

    /// Passes bits just peeked at.
    #[inline]
    pub const fn pass(&mut self, count: u32) {
        self.held <<= count;
        self.count = self.count.saturating_sub(count);
    }

    /// The next `count` bits, up to 32, as a number.
    pub(super) fn bits(&mut self, count: u32) -> u32 {
        let value = self.peek(count);
        self.pass(count);
        value
    }

    /// How many noughts come before the next one, up to `most`; the one is
    /// passed too, unless `most` noughts came first.
    pub(super) fn noughts(&mut self, most: u32) -> u32 {
        let (run, here) = (self.peek(32).leading_zeros(), most.min(32));
        if run < here {
            self.pass(run + 1);
            return run;
        }
        self.pass(here);
        if here < most { here + self.noughts(most - here) } else { most }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod writer;
