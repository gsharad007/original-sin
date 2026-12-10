//! Checks made before avif-parse reads a file. It sets memory aside by the
//! sizes and counts a file gives, and copies the pieces the file says its
//! pictures are stored in, so a small broken file could have it ask for
//! gigabytes. A file is refused here when a box claims more than holds
//! it, a count is more than its box has room for, or the pieces add up to
//! more than a few times the file.

use crate::boxes::{boxes, fits, long, word};

/// The most pieces a file's items may be stored in, all told: a picture is
/// stored in one or a few, and a file holds a few items.
const MOST_PIECES: u64 = 4096;
/// How many times its own length the pieces of a file may add up to: items
/// may share bytes, and a piece may run to the end of the file.
const MOST_COPIES: u64 = 4;

/// Whether avif-parse may read the file without being led to set aside or
/// copy more than a few times its length.
pub(super) fn sound(file: &[u8]) -> bool {
    let length = file.len() as u64;
    fits(file) && boxes(file).all(|(kind, body)| &kind != b"meta" || meta(body, length))
}

fn meta(body: &[u8], length: u64) -> bool {
    let Some(inner) = body.get(4..) else { return false };
    fits(inner)
        && boxes(inner).all(|(kind, body)| match &kind {
            b"iprp" => fits(body) && boxes(body).all(|(kind, ipco)| &kind != b"ipco" || fits(ipco)),
            b"iinf" => infos(body),
            b"iloc" => placed(body, length).is_some_and(|bytes| bytes <= length * MOST_COPIES),
            _ => true,
        })
}

/// Whether the `iinf` box has room for as many entries as it counts, each
/// a box of at least a header.
fn infos(body: &[u8]) -> bool {
    let (count, start) = match body.first() {
        Some(0) => (word(body, 4).map(u64::from), 6),
        _ => (long(body, 4).map(u64::from), 8),
    };
    count.is_some_and(|count| count * 8 <= body.len().saturating_sub(start) as u64)
}

/// How many bytes the pieces an `iloc` box places add up to, or `None` if
/// it counts more items than it has room for, or too many pieces.
fn placed(body: &[u8], length: u64) -> Option<u64> {
    let mut at = Numbers(body);
    let widths = Widths::read(&mut at)?;
    let items = at.take(widths.id)?;
    (items * widths.item() <= at.0.len() as u64).then_some(())?;
    let (mut pieces, mut bytes) = (0, 0_u64);
    for _ in 0..items {
        at.take(widths.id + widths.method + 2)?;
        let base = at.take(widths.base)?;
        let count = at.take(2)?;
        pieces += count;
        (pieces <= MOST_PIECES).then_some(())?;
        for _ in 0..count {
            bytes = bytes.saturating_add(widths.piece(&mut at, base, length)?);
        }
    }
    Some(bytes)
}

/// The widths in bytes of the numbers an `iloc` box gives for each item.
struct Widths {
    /// The item's id, and the count of items.
    id: u64,
    /// How the item is stored, in versions 1 and 2.
    method: u64,
    /// Where the item's pieces are counted from.
    base: u64,
    /// A piece's index, in versions 1 and 2.
    index: u64,
    /// Where a piece starts.
    offset: u64,
    /// How long a piece is: none means it runs to the end.
    length: u64,
}

impl Widths {
    fn read(at: &mut Numbers<'_>) -> Option<Self> {
        let version = at.take(1)?;
        at.take(3)?;
        let (sizes, more) = (at.take(1)?, at.take(1)?);
        Some(Self {
            id: if version == 2 { 4 } else { 2 },
            method: if version == 0 { 0 } else { 2 },
            base: more >> 4,
            index: if version == 0 { 0 } else { more & 15 },
            offset: sizes >> 4,
            length: sizes & 15,
        })
    }

    /// How many bytes the next piece holds, of a file of `length` bytes,
    /// for an item whose pieces are counted from `base`.
    fn piece(&self, at: &mut Numbers<'_>, base: u64, length: u64) -> Option<u64> {
        at.take(self.index)?;
        let from = base.saturating_add(at.take(self.offset)?);
        match at.take(self.length)? {
            0 => Some(length.saturating_sub(from)),
            run => Some(run),
        }
    }

    /// The fewest bytes an item can take: its id, how it is stored, its
    /// data reference, its base and its count of pieces.
    const fn item(&self) -> u64 {
        self.id + self.method + 2 + self.base + 2
    }
}

/// Big-endian numbers read one after another.
struct Numbers<'a>(&'a [u8]);

impl Numbers<'_> {
    /// The next `width` bytes as a number, which is 0 when `width` is.
    fn take(&mut self, width: u64) -> Option<u64> {
        let (number, rest) = self.0.split_at_checked(usize::try_from(width).ok()?)?;
        self.0 = rest;
        Some(number.iter().fold(0, |sum, &byte| sum << 8 | u64::from(byte)))
    }
}
