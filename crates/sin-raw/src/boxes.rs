//! The boxes of CR3 files, and of MP4 and MOV films: each a length, four
//! letters for its kind, and what it holds, often more boxes.

use super::tiff::Order;

/// The box Canon keeps what the camera says of a photo in: one of a kind
/// given by sixteen bytes.
pub(crate) const CANON: [u8; 16] = [
    0x85, 0xc0, 0xb6, 0x87, 0x82, 0x0f, 0x11, 0xe0, 0x81, 0x11, 0xf4, 0xce, 0x46, 0x2b, 0x6a, 0x48,
];

/// The boxes in these bytes, with their kinds, up to one that does not
/// fit.
pub fn boxes(bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let (length, head) = length(rest)?;
        let kind = *rest.get(4..)?.first_chunk()?;
        let body = rest.get(head..length)?;
        rest = rest.get(length..)?;
        Some((kind, body))
    })
}

/// The first box's length and that of what comes before its contents.
/// Nought says it runs to the end, and one that the length follows in
/// eight bytes.
fn length(bytes: &[u8]) -> Option<(usize, usize)> {
    match Order::Big.u32(bytes, 0)? {
        0 => Some((bytes.len(), 8)),
        1 => Some((usize::try_from(Order::Big.u64(bytes, 8)?).ok()?, 16)),
        length => Some((usize::try_from(length).ok()?, 8)),
    }
}

/// What the first box of this kind holds.
pub(crate) fn within(bytes: &[u8], wanted: [u8; 4]) -> Option<&[u8]> {
    boxes(bytes).find(|(kind, _)| *kind == wanted).map(|(_, body)| body)
}

/// What the first box of a kind given by sixteen bytes holds.
pub(crate) fn inside(bytes: &[u8], wanted: [u8; 16]) -> Option<&[u8]> {
    let mut long = boxes(bytes).filter(|(kind, _)| kind == b"uuid");
    long.find_map(|(_, body)| body.strip_prefix(&wanted))
}

#[cfg(test)]
mod tests;
