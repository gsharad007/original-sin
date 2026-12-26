//! Just enough of TIFF to find a raw file's sensor data and the tags that
//! say how to develop it. Every offset and count is checked against the
//! file, and only so many directories are followed, so a broken or hostile
//! file is refused rather than read past its end or round in a loop.

use sin_cast::{NearestFrom, SaturatingFrom};
use std::collections::HashMap;

/// No more directories than this are tried in one file.
const MOST_DIRECTORIES: usize = 64;
/// No directory may hold more entries than this.
const MOST_ENTRIES: u16 = 1024;

pub(super) const SUB_IFDS: u16 = 330;

/// Big- or little-endian, as the file says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Little,
    Big,
}

impl Order {
    pub(super) fn u16(self, bytes: &[u8], at: usize) -> Option<u16> {
        let pair: [u8; 2] = bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(pair),
            Self::Big => u16::from_be_bytes(pair),
        })
    }

    pub(super) fn u32(self, bytes: &[u8], at: usize) -> Option<u32> {
        let four: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(four),
            Self::Big => u32::from_be_bytes(four),
        })
    }

    pub(super) fn u64(self, bytes: &[u8], at: usize) -> Option<u64> {
        let eight: [u8; 8] = bytes.get(at..at.checked_add(8)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u64::from_le_bytes(eight),
            Self::Big => u64::from_be_bytes(eight),
        })
    }
}

/// One tag's values, still in the file, and where they start in it.
#[derive(Clone, Copy, Debug)]
struct Entry<'a> {
    kind: u16,
    count: usize,
    at: usize,
    data: &'a [u8],
}

/// One directory: its tags and where its values are.
#[derive(Clone, Debug)]
pub(super) struct Ifd<'a> {
    order: Order,
    entries: HashMap<u16, Entry<'a>>,
}

/// The bytes one value of a TIFF type takes, for the types used here.
pub(super) const fn width(kind: u16) -> Option<usize> {
    match kind {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

impl<'a> Ifd<'a> {
    /// The directory at `at`, and where the next one is.
    pub(super) fn read(bytes: &'a [u8], order: Order, at: usize) -> Option<(Self, usize)> {
        let count = order.u16(bytes, at)?;
        if count > MOST_ENTRIES {
            return None;
        }
        let mut entries = HashMap::new();
        for index in 0..usize::from(count) {
            let place = at + 2 + index * 12;
            let tag = order.u16(bytes, place)?;
            if let Some(entry) = entry(bytes, order, place) {
                entries.insert(tag, entry);
            }
        }
        let next = order.u32(bytes, at + 2 + usize::from(count) * 12)?;
        Some((Self { order, entries }, usize::try_from(next).ok()?))
    }

    pub(super) const fn order(&self) -> Order {
        self.order
    }

    pub(super) fn has(&self, tag: u16) -> bool {
        self.entries.contains_key(&tag)
    }

    /// A tag's values as whole numbers; signed ones below nought are none.
    pub(super) fn numbers(&self, tag: u16) -> Option<Vec<u64>> {
        let entry = self.entries.get(&tag)?;
        let size = width(entry.kind)?;
        (0..entry.count).map(|index| self.number(entry, index * size)).collect()
    }

    fn number(&self, entry: &Entry<'_>, at: usize) -> Option<u64> {
        let order = self.order;
        match entry.kind {
            1 | 7 => entry.data.get(at).map(|&byte| u64::from(byte)),
            3 => order.u16(entry.data, at).map(u64::from),
            4 | 13 => order.u32(entry.data, at).map(u64::from),
            8 => order.u16(entry.data, at).and_then(|v| u64::try_from(v.cast_signed()).ok()),
            9 => order.u32(entry.data, at).and_then(|v| u64::try_from(v.cast_signed()).ok()),
            5 | 10 | 11 | 12 => self.real(entry, at).filter(|v| *v >= 0.0).map(whole),
            // WHY: text and signed bytes are no numbers here
            _ => None,
        }
    }

    /// A tag's values as real numbers, fractions included.
    pub(super) fn reals(&self, tag: u16) -> Option<Vec<f64>> {
        let entry = self.entries.get(&tag)?;
        let size = width(entry.kind)?;
        (0..entry.count).map(|index| self.real(entry, index * size)).collect()
    }

    fn real(&self, entry: &Entry<'_>, at: usize) -> Option<f64> {
        let order = self.order;
        match entry.kind {
            5 | 10 => self.fraction(entry, at),
            11 => Some(f64::from(f32::from_bits(order.u32(entry.data, at)?))),
            12 => Some(f64::from_bits(order.u64(entry.data, at)?)),
            8 => order.u16(entry.data, at).map(|v| f64::from(v.cast_signed())),
            9 => order.u32(entry.data, at).map(|v| f64::from(v.cast_signed())),
            _ => self.number(entry, at).map(f64::nearest_from),
        }
    }

    /// A rational, signed when its kind is 10; none over nought.
    fn fraction(&self, entry: &Entry<'_>, at: usize) -> Option<f64> {
        let word = |offset: usize| self.order.u32(entry.data, at + offset);
        let (top, bottom) = (word(0)?, word(4)?);
        let (top, bottom) = if entry.kind == 10 {
            (f64::from(top.cast_signed()), f64::from(bottom.cast_signed()))
        } else {
            (f64::from(top), f64::from(bottom))
        };
        (bottom != 0.0).then(|| top / bottom)
    }

    pub(super) fn number_at(&self, tag: u16, index: usize) -> Option<u64> {
        self.numbers(tag)?.get(index).copied()
    }

    /// The first of each of two tags' numbers.
    pub(super) fn pair(&self, one: u16, other: u16) -> Option<(usize, usize)> {
        let number = |tag| usize::try_from(self.number_at(tag, 0)?).ok();
        Some((number(one)?, number(other)?))
    }

    /// A tag's bytes as they are, for byte and undefined tags.
    pub(super) fn bytes(&self, tag: u16) -> Option<&'a [u8]> {
        self.entries.get(&tag).map(|entry| entry.data)
    }

    /// Where a tag's values start in the file.
    pub(super) fn offset(&self, tag: u16) -> Option<usize> {
        self.entries.get(&tag).map(|entry| entry.at)
    }

    /// A text tag, up to its first nought.
    pub(super) fn text(&self, tag: u16) -> Option<&'a str> {
        let entry = self.entries.get(&tag).filter(|entry| entry.kind == 2)?;
        std::str::from_utf8(entry.data.split(|&byte| byte == 0).next().unwrap_or_default()).ok()
    }
}

fn whole(value: f64) -> u64 {
    u64::saturating_from(value)
}

/// An entry's values: in the entry itself when they fit in four bytes,
/// else where its offset points; none when they would run past the end.
fn entry(bytes: &[u8], order: Order, place: usize) -> Option<Entry<'_>> {
    let kind = order.u16(bytes, place + 2)?;
    let count = size_at(bytes, order, place + 4)?;
    let length = count.checked_mul(width(kind)?)?;
    let start = if length <= 4 { Some(place + 8) } else { size_at(bytes, order, place + 8) }?;
    let data = bytes.get(start..start.checked_add(length)?)?;
    Some(Entry { kind, count, at: start, data })
}

/// The 32-bit count or offset at `at`.
fn size_at(bytes: &[u8], order: Order, at: usize) -> Option<usize> {
    usize::try_from(order.u32(bytes, at)?).ok()
}

/// Every directory in the file: the chain from the header, and the
/// directories each one names as its sub-directories.
pub(super) fn directories(bytes: &[u8]) -> Option<Vec<Ifd<'_>>> {
    let (order, first) = header(bytes)?;
    let mut waiting = vec![first];
    let (mut found, mut seen) = (Vec::new(), Vec::new());
    while let Some(at) = waiting.pop() {
        if seen.len() >= MOST_DIRECTORIES {
            break;
        }
        if at == 0 || seen.contains(&at) {
            continue;
        }
        seen.push(at);
        let Some((ifd, next)) = Ifd::read(bytes, order, at) else { continue };
        // WHY: its sub-directories are read next, in order, then the chain
        waiting.push(next);
        let mut subs = ifd.numbers(SUB_IFDS).unwrap_or_default();
        subs.truncate(MOST_DIRECTORIES);
        waiting.extend(subs.into_iter().rev().filter_map(|sub| usize::try_from(sub).ok()));
        found.push(ifd);
    }
    Some(found)
}

/// The file's byte order and where its first directory is. Olympus and
/// Panasonic put marks of their own in place of TIFF's 42.
pub(super) fn header(bytes: &[u8]) -> Option<(Order, usize)> {
    let order = match bytes.get(..4)? {
        [b'I', b'I', 42 | 0x55, 0] | [b'I', b'I', b'R', b'O' | b'S'] => Order::Little,
        [b'M', b'M', 0, 42] | [b'M', b'M', b'O', b'R'] => Order::Big,
        _ => return None,
    };
    Some((order, usize::try_from(order.u32(bytes, 4)?).ok()?))
}

#[cfg(test)]
mod tests;
