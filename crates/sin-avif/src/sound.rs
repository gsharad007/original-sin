//! Checks made before a file's items are read. Their pieces are copied
//! out of the file, so a small broken file could have them copied
//! millions of times. A file is refused here when a box claims more than
//! holds it, a count is more than its box has room for, or the pieces add
//! up to more than a few times the file.

use crate::boxes::{boxes, fits, long, word};
use crate::items::places;
use sin_cast::SaturatingFrom;

/// Whether the file's items may be read without being led to copy more
/// than a few times its length.
pub(super) fn sound(file: &[u8]) -> bool {
    let length = u64::saturating_from(file.len());
    fits(file) && boxes(file).all(|(kind, body)| &kind != b"meta" || meta(body, length))
}

fn meta(body: &[u8], length: u64) -> bool {
    let Some(inner) = body.get(4..) else { return false };
    fits(inner)
        && boxes(inner).all(|(kind, body)| match &kind {
            b"iprp" => fits(body) && boxes(body).all(|(kind, ipco)| &kind != b"ipco" || fits(ipco)),
            b"iinf" => infos(body),
            b"iloc" => places(body, length).is_some(),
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
    count.is_some_and(|count| count * 8 <= u64::saturating_from(body.len().saturating_sub(start)))
}
