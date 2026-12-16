use std::fmt;

/// The BLAKE3 hash of a file's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    /// The hash with these bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The hash's bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The hash written as 64 hex digits, as `Display` writes it; none if the
    /// text is not one.
    #[must_use]
    pub fn parse_hex(text: &str) -> Option<Self> {
        from_hex(text.trim().as_bytes()).map(Self)
    }
}

/// The bytes the hex digits spell, two digits to a byte; none unless there
/// are exactly two digits for each byte.
pub(crate) fn from_hex<const N: usize>(digits: &[u8]) -> Option<[u8; N]> {
    let nibble = |digit: u8| char::from(digit).to_digit(16).and_then(|n| u8::try_from(n).ok());
    let (pairs, rest) = digits.as_chunks::<2>();
    if pairs.len() != N || !rest.is_empty() {
        return None;
    }
    let mut bytes = [0u8; N];
    for (slot, &[high, low]) in bytes.iter_mut().zip(pairs) {
        *slot = nibble(high)? * 16 + nibble(low)?;
    }
    Some(bytes)
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// A 64-bit difference hash of a picture: copies that are resized or
/// recompressed differ in few bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VisualHash(u64);

impl VisualHash {
    /// The most bits two pictures' hashes may differ in for them to look
    /// alike.
    pub const LOOKALIKE_MAX_DISTANCE: u32 = 6;

    /// The hash with these bits.
    #[must_use]
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// The hash's bits.
    #[must_use]
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// How many bits the two hashes differ in.
    #[must_use]
    pub const fn distance(self, other: Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }

    /// Whether the two pictures look alike.
    #[must_use]
    pub const fn looks_like(self, other: Self) -> bool {
        self.distance(other) <= Self::LOOKALIKE_MAX_DISTANCE
    }
}
