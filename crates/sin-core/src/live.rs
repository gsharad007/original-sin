use std::fmt;

/// The identifier Apple writes into both halves of a Live Photo, the
/// picture's maker note and the video's metadata: a UUID, kept as its
/// sixteen bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LiveId([u8; 16]);

impl LiveId {
    /// The most a Live Photo's video weighs: three seconds even in 4K are
    /// a fraction of this, while a video of its own is usually more.
    pub const MOST_VIDEO_BYTES: u64 = 50 << 20;

    /// The identifier with these bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The identifier's bytes.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; 16] {
        self.0
    }

    /// `8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F`, in either case, with its
    /// dashes where a UUID has them or with none, and any padding Apple
    /// leaves after it; nothing else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_end_matches('\0').trim();
        let digits: Vec<u8> = match text.len() {
            32 => text.bytes().collect(),
            36 if [8, 13, 18, 23].iter().all(|&at| text.as_bytes().get(at) == Some(&b'-')) => {
                text.bytes().filter(|&byte| byte != b'-').collect()
            }
            _ => return None,
        };
        let nibble = |digit: u8| char::from(digit).to_digit(16).and_then(|n| u8::try_from(n).ok());
        let mut bytes = [0u8; 16];
        let (pairs, rest) = digits.as_chunks::<2>();
        if pairs.len() != 16 || !rest.is_empty() {
            return None;
        }
        for (slot, &[high, low]) in bytes.iter_mut().zip(pairs) {
            *slot = nibble(high)? * 16 + nibble(low)?;
        }
        Some(Self(bytes))
    }
}

impl fmt::Display for LiveId {
    /// As Apple writes it: upper case, dashed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, byte) in self.0.iter().enumerate() {
            if matches!(at, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02X}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPLE: &str = "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F";

    #[test]
    fn apples_identifiers_are_read_in_any_case_and_written_as_apple_does() {
        let id = LiveId::parse(APPLE).expect("a UUID");
        assert_eq!(id.to_string(), APPLE);
        assert_eq!(LiveId::parse(&APPLE.to_lowercase()), Some(id));
        assert_eq!(LiveId::parse(&APPLE.replace('-', "")), Some(id));
        assert_eq!(LiveId::parse(&format!("{APPLE}\0\0")), Some(id), "padded");
        assert_eq!(LiveId::from_bytes(id.to_bytes()), id);
    }

    #[test]
    fn anything_but_a_uuid_is_no_identifier() {
        let wrong = [
            "",
            "8E7D0E6C",
            "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6",
            "8E7D0E6C1-B7E-4C8B-9E2A-1A2B3C4D5E6F",
            "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6G",
            "+E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F",
            "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5\u{c9}",
            "8E7D0E6C 1B7E 4C8B 9E2A 1A2B3C4D5E6F",
        ];
        for text in wrong {
            assert_eq!(LiveId::parse(text), None, "{text}");
        }
    }
}
