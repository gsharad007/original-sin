//! Bits written end to end, for tests that make sensor data to read.

/// Bits written end to end, the highest of each byte first.
#[derive(Default)]
pub(crate) struct Writer {
    bits: Vec<bool>,
}

impl Writer {
    /// The lowest `count` bits of `value`, noughts before them past 32.
    pub(crate) fn put(&mut self, value: u32, count: u32) {
        let bit = |at: u32| value.checked_shr(at).unwrap_or(0) & 1 == 1;
        self.bits.extend((0..count).rev().map(bit));
    }

    /// So many noughts, and a one.
    pub(crate) fn run(&mut self, noughts: u32) {
        self.put(0, noughts);
        self.put(1, 1);
    }

    /// Everything written, the last byte filled up with noughts.
    pub(crate) fn bytes(self) -> Vec<u8> {
        let byte = |bits: &[bool]| {
            (0..8).fold(0, |byte, at| byte << 1 | u8::from(bits.get(at).is_some_and(|&bit| bit)))
        };
        self.bits.chunks(8).map(byte).collect()
    }
}
