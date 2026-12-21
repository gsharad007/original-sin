//! TIFF keeps its packet in tag 700 of its first directory.
//!
//! Nothing in the file is moved. A packet that fits where the old one was
//! is written there, with the room left over as spaces. Otherwise the old
//! one is blanked and the new one, with room to grow, goes at the end; a
//! file with no packet also gets a copy of its first directory there, with
//! the tag added, and its header points to that.

use std::ops::Range;

use super::{Make, ROOM, padded, unpadded};

const XMP_TAG: u16 = 700;
const BYTE: u16 = 1;
const UNDEFINED: u16 = 7;
/// The size of one directory entry.
const ENTRY: usize = 12;
const UNREADABLE: &str = "it is not a TIFF file this app can read";
const DIFFERED: &str = "the new file's picture differed";

/// Whether the bytes are a TIFF file (not a `BigTIFF` one).
pub(super) fn is_tiff(bytes: &[u8]) -> bool {
    bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")
}

/// The file's byte order: Motorola's, big end first, or Intel's.
#[derive(Clone, Copy, Debug)]
struct Order {
    big: bool,
}

impl Order {
    fn u16(self, bytes: &[u8], at: usize) -> Option<u16> {
        let two = bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.big { u16::from_be_bytes(two) } else { u16::from_le_bytes(two) })
    }

    fn u32(self, bytes: &[u8], at: usize) -> Option<u32> {
        let four = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.big { u32::from_be_bytes(four) } else { u32::from_le_bytes(four) })
    }

    const fn two(self, value: u16) -> [u8; 2] {
        if self.big { value.to_be_bytes() } else { value.to_le_bytes() }
    }

    const fn four(self, value: u32) -> [u8; 4] {
        if self.big { value.to_be_bytes() } else { value.to_le_bytes() }
    }
}

/// One entry of a directory, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    at: usize,
    tag: u16,
    kind: u16,
    count: u32,
    value: [u8; 4],
}

impl Entry {
    /// Where the entry's bytes are, for one-byte kinds: in the entry
    /// itself when four or fewer.
    fn place(self, order: Order) -> Option<Range<usize>> {
        let length = usize::try_from(self.count).ok()?;
        let start = if length <= 4 {
            self.at + 8
        } else {
            usize::try_from(order.u32(&self.value, 0)?).ok()?
        };
        Some(start..start.checked_add(length)?)
    }

    const fn is_inline(self) -> bool {
        self.count <= 4
    }
}

/// The first directory: its entries and the pointer to the next.
struct Directory {
    entries: Vec<Entry>,
    next: [u8; 4],
}

fn first(bytes: &[u8], order: Order) -> Option<Directory> {
    let at = usize::try_from(order.u32(bytes, 4)?).ok()?;
    let count = usize::from(order.u16(bytes, at)?);
    let entry = |n: usize| entry_at(bytes, order, at + 2 + n * ENTRY);
    let entries = (0..count).map(entry).collect::<Option<Vec<_>>>()?;
    let next = at + 2 + count * ENTRY;
    Some(Directory { entries, next: bytes.get(next..next + 4)?.try_into().ok()? })
}

/// The directory entry at `at`.
fn entry_at(bytes: &[u8], order: Order, at: usize) -> Option<Entry> {
    let value = bytes.get(at + 8..at + ENTRY)?.try_into().ok()?;
    let (tag, kind, count) =
        (order.u16(bytes, at)?, order.u16(bytes, at + 2)?, order.u32(bytes, at + 4)?);
    Some(Entry { at, tag, kind, count, value })
}

/// The file with the packet `make` gives in tag 700, or `None` if it
/// already says the same.
pub(super) fn rewrite(bytes: &[u8], make: Make<'_>) -> Result<Option<Vec<u8>>, String> {
    let order = Order { big: bytes.starts_with(b"MM") };
    let directory = first(bytes, order).ok_or(UNREADABLE)?;
    let old = directory.entries.iter().copied().find(|entry| entry.tag == XMP_TAG);
    let (place, existing) = existing(bytes, order, old)?;
    let packet = make(existing.as_deref());
    if existing.as_deref() == Some(unpadded(&packet).as_str()) {
        return Ok(None);
    }
    let out = match (old, place) {
        (Some(entry), Some(place)) if !entry.is_inline() && packet.len() <= place.len() => {
            overwritten(bytes, place, &packet)?
        }
        _ => appended(bytes, order, (&directory, old), &packet)?,
    };
    check(bytes, &out, order, (&directory, old), &packet)?;
    Ok(Some(out))
}

/// The file with the packet written over the old one, padded to fill its
/// place.
fn overwritten(bytes: &[u8], place: Range<usize>, packet: &str) -> Result<Vec<u8>, String> {
    let mut out = bytes.to_vec();
    let room = place.len() - packet.len();
    out.get_mut(place).ok_or(UNREADABLE)?.copy_from_slice(&padded(packet, room));
    Ok(out)
}

/// Where the packet in the file is, and what it says without its room.
fn existing(
    bytes: &[u8],
    order: Order,
    old: Option<Entry>,
) -> Result<(Option<Range<usize>>, Option<String>), String> {
    if old.is_some_and(|entry| !matches!(entry.kind, BYTE | UNDEFINED)) {
        return Err("its details are kept in a form this app does not rewrite".to_owned());
    }
    let place = old.map(|entry| entry.place(order).ok_or(UNREADABLE)).transpose()?;
    let text = place.clone().map(|place| bytes.get(place).ok_or(UNREADABLE)).transpose()?;
    let text = text.map(std::str::from_utf8).transpose();
    Ok((place, text.map_err(|_| "its details are not text")?.map(unpadded)))
}

/// The file with the packet at its end, the old one blanked, and the entry
/// for it changed or added.
fn appended(
    bytes: &[u8],
    order: Order,
    (directory, old): (&Directory, Option<Entry>),
    packet: &str,
) -> Result<Vec<u8>, String> {
    let mut out = bytes.to_vec();
    let place = old.filter(|entry| !entry.is_inline()).and_then(|e| e.place(order));
    if let Some(was) = place.and_then(|place| out.get_mut(place)) {
        was.fill(b' ');
    }
    let data = padded(packet, ROOM);
    let count = u32::try_from(data.len()).map_err(|_| "there is too much to say")?;
    let at = end_offset(&mut out)?;
    out.extend_from_slice(&data);
    let written = [&order.two(XMP_TAG)[..], &order.two(BYTE), &order.four(count), &order.four(at)];
    let written: [u8; ENTRY] = written.concat().try_into().map_err(|_| UNREADABLE)?;
    match old {
        Some(entry) => {
            out.get_mut(entry.at..entry.at + ENTRY).ok_or(UNREADABLE)?.copy_from_slice(&written);
        }
        None => add_directory(bytes, &mut out, order, (directory, written))?,
    }
    Ok(out)
}

/// Puts a copy of the first directory with the packet's entry added at the
/// end of `out`, and points the header to it.
fn add_directory(
    bytes: &[u8],
    out: &mut Vec<u8>,
    order: Order,
    (directory, written): (&Directory, [u8; ENTRY]),
) -> Result<(), String> {
    let mut entries: Vec<&[u8]> = directory
        .entries
        .iter()
        .map(|e| bytes.get(e.at..e.at + ENTRY).ok_or(UNREADABLE))
        .collect::<Result<_, _>>()?;
    let before = directory.entries.iter().position(|e| e.tag > XMP_TAG).unwrap_or(entries.len());
    entries.insert(before, &written);
    let count = u16::try_from(entries.len()).map_err(|_| "it has too many tags")?;
    let at = end_offset(out)?;
    out.extend_from_slice(&order.two(count));
    out.extend(entries.concat());
    out.extend_from_slice(&directory.next);
    out.get_mut(4..8).ok_or(UNREADABLE)?.copy_from_slice(&order.four(at));
    Ok(())
}

/// The end of the file, padded to an even offset as TIFF asks.
fn end_offset(out: &mut Vec<u8>) -> Result<u32, String> {
    if out.len() % 2 == 1 {
        out.push(0);
    }
    u32::try_from(out.len()).map_err(|_| "the file would be too big".to_owned())
}

/// Whether the new file's first directory holds the same entries but the
/// packet's, its packet reads back, and every byte of the old file is the
/// same but the header's pointer, the packet's entry and the old packet.
fn check(
    bytes: &[u8],
    out: &[u8],
    order: Order,
    (directory, old): (&Directory, Option<Entry>),
    packet: &str,
) -> Result<(), String> {
    let new = first(out, order).ok_or(DIFFERED)?;
    let others = |directory: &Directory| -> Vec<(u16, u16, u32, [u8; 4])> {
        let kept = directory.entries.iter().filter(|e| e.tag != XMP_TAG);
        kept.map(|e| (e.tag, e.kind, e.count, e.value)).collect()
    };
    let written = new.entries.iter().find(|e| e.tag == XMP_TAG).and_then(|e| e.place(order));
    let text = written.and_then(|place| out.get(place)).and_then(|t| std::str::from_utf8(t).ok());
    let mut changeable: Vec<Range<usize>> = Vec::with_capacity(3);
    changeable.push(4..8);
    changeable.extend(old.map(|entry| entry.at..entry.at + ENTRY));
    changeable.extend(old.filter(|e| !e.is_inline()).and_then(|e| e.place(order)));
    let same = others(directory) == others(&new)
        && directory.next == new.next
        && text.map(unpadded) == Some(unpadded(packet))
        && out.get(..bytes.len()).is_some_and(|head| same_but(bytes, head, &mut changeable));
    same.then_some(()).ok_or_else(|| DIFFERED.to_owned())
}

/// Whether `a` and `b`, of one length, are the same outside `changeable`.
fn same_but(a: &[u8], b: &[u8], changeable: &mut [Range<usize>]) -> bool {
    changeable.sort_by_key(|range| range.start);
    let mut at = 0;
    for range in changeable.iter() {
        let until = range.start.min(a.len());
        if at < until && a.get(at..until) != b.get(at..until) {
            return false;
        }
        at = at.max(range.end.min(a.len()));
    }
    a.get(at..) == b.get(at..)
}

#[cfg(test)]
mod tests;
