//! Apple's maker note: what iPhones write in a photo's Exif beyond the
//! standard tags.
//!
//! It starts `Apple iOS`, a version and the byte order (`MM`), then a
//! TIFF directory whose offsets count from the note's first byte. Only the
//! content identifier is read, which the photo's Live Photo video carries
//! too.

use exif::{In, Tag, Value};
use sin_core::LiveId;

const HEADER: &[u8] = b"Apple iOS\0";
/// Where the directory starts, after the header, version and byte order.
const DIRECTORY: usize = 14;
const CONTENT_IDENTIFIER: u16 = 0x0011;
const ASCII: u16 = 2;
/// More entries than any iPhone writes: a note claiming more is broken.
const MOST_ENTRIES: usize = 512;

/// The Live Photo identifier in a photo's Apple maker note, if it has one.
pub(crate) fn live_id(exif: &exif::Exif) -> Option<LiveId> {
    let field = exif.get_field(Tag::MakerNote, In::PRIMARY)?;
    let Value::Undefined(note, _) = &field.value else { return None };
    content_identifier(note)
}

/// The content identifier in the bytes of a maker note.
fn content_identifier(note: &[u8]) -> Option<LiveId> {
    if !note.starts_with(HEADER) {
        return None;
    }
    let big = match note.get(12..DIRECTORY)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let read = Reader { note, big };
    let count = usize::from(read.u16_at(DIRECTORY)?).min(MOST_ENTRIES);
    let entry = (0..count)
        .map(|index| DIRECTORY + 2 + 12 * index)
        .find(|&at| read.u16_at(at) == Some(CONTENT_IDENTIFIER))?;
    let length = usize::try_from(read.u32_at(entry + 4)?).ok()?;
    if read.u16_at(entry + 2)? != ASCII {
        return None;
    }
    // WHY: an identifier is never short enough to be kept in the entry itself
    let at = usize::try_from(read.u32_at(entry + 8)?).ok()?;
    let text = note.get(at..at.checked_add(length)?)?;
    LiveId::parse(std::str::from_utf8(text).ok()?)
}

/// Numbers in the note, in its byte order.
struct Reader<'a> {
    note: &'a [u8],
    big: bool,
}

impl Reader<'_> {
    fn u16_at(&self, at: usize) -> Option<u16> {
        let bytes: [u8; 2] = self.note.get(at..at + 2)?.try_into().ok()?;
        Some(if self.big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        let bytes: [u8; 4] = self.note.get(at..at + 4)?.try_into().ok()?;
        Some(if self.big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
    }
}

#[cfg(test)]
pub(crate) mod tests;
