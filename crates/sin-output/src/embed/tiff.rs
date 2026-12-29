//! TIFF keeps its packet in tag 700 of its first directory.
//!
//! Nothing in the file is moved: the packet goes at the end, after it a
//! copy of the first directory with the tag added, and the header points to
//! that.

use std::ops::Range;

const XMP_TAG: u16 = 700;
const BYTE: u16 = 1;
/// The size of one directory entry.
const ENTRY: usize = 12;
/// Where the header says where the first directory is.
const POINTER: Range<usize> = 4..8;

/// The first directory of a file: its entries, and what comes after them.
fn directory(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = u32::from_le_bytes(bytes.get(POINTER)?.try_into().ok()?);
    let (count, rest) = bytes.get(usize::try_from(at).ok()?..)?.split_first_chunk()?;
    let (entries, rest) = rest.split_at_checked(usize::from(u16::from_le_bytes(*count)) * ENTRY)?;
    Some((entries, rest.get(..4)?))
}

/// These entries with one more for the packet, of this length at `place`,
/// and how many there are before them.
fn with_packet(entries: &[u8], length: usize, place: u32) -> Option<Vec<u8>> {
    let (before, after) = entries.split_at_checked(lesser(entries) * ENTRY)?;
    let count = u16::try_from(entries.len() / ENTRY + 1).ok()?.to_le_bytes();
    let (tag, kind) = (XMP_TAG.to_le_bytes(), BYTE.to_le_bytes());
    let (length, place) = (u32::try_from(length).ok()?.to_le_bytes(), place.to_le_bytes());
    Some([&count, before, &tag, &kind, &length, &place, after].concat())
}

/// The file, little end first, with the packet in tag 700.
pub(super) fn with(bytes: &[u8], packet: &str) -> Option<Vec<u8>> {
    let (entries, next) = directory(bytes)?;
    let mut out = bytes.to_vec();
    let place = end_offset(&mut out)?;
    out.extend_from_slice(packet.as_bytes());
    let directory = end_offset(&mut out)?;
    out.extend(with_packet(entries, packet.len(), place)?);
    out.extend_from_slice(next);
    out.get_mut(POINTER)?.copy_from_slice(&directory.to_le_bytes());
    Some(out)
}

/// How many entries come before the packet's, being in order of their tags.
fn lesser(entries: &[u8]) -> usize {
    let (entries, _) = entries.as_chunks::<ENTRY>();
    let is_before =
        |&&[low, high, ..]: &&[u8; ENTRY]| (0..XMP_TAG).contains(&u16::from_le_bytes([low, high]));
    entries.iter().take_while(is_before).count()
}

/// The end of the file, padded to an even offset as TIFF asks.
fn end_offset(out: &mut Vec<u8>) -> Option<u32> {
    if out.len() % 2 == 1 {
        out.push(0);
    }
    u32::try_from(out.len()).ok()
}
