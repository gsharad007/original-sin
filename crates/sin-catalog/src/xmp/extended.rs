//! The rest of a JPEG's packet too long for one segment of 64 KB: Adobe's
//! extended XMP, in numbered parts, each in an `APP1` segment of its own.

const APP1: u8 = 0xE1;
/// The start of the image data, which no details come after.
const START_OF_SCAN: u8 = 0xDA;
/// What a segment that holds a part starts with.
pub const PART: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
/// The hash of the whole, in hex digits, that each part starts with.
const HASH: usize = 32;

/// The whole of a JPEG's extended packet, if it has one and all of it is
/// there.
pub(super) fn rest(bytes: &[u8]) -> Option<String> {
    let mut parts: Vec<Part<'_>> = segments(bytes).filter_map(part).collect();
    let (hash, length) = parts.first().map(|part| (part.hash, part.length))?;
    parts.retain(|part| part.hash == hash);
    parts.sort_by_key(|part| part.offset);
    let whole = parts.iter().map(|part| part.data).collect::<Vec<_>>().concat();
    let text = String::from_utf8(whole).ok()?;
    (u32::try_from(text.len()).ok()? == length).then_some(text)
}

struct Part<'a> {
    hash: &'a [u8],
    /// How long the whole is.
    length: u32,
    /// Where in the whole this part goes.
    offset: u32,
    data: &'a [u8],
}

fn part((marker, body): (u8, &[u8])) -> Option<Part<'_>> {
    let body = body.strip_prefix(PART).filter(|_| marker == APP1)?;
    let (hash, body) = body.split_at_checked(HASH)?;
    let (length, body) = body.split_first_chunk()?;
    let (offset, data) = body.split_first_chunk()?;
    let (length, offset) = (u32::from_be_bytes(*length), u32::from_be_bytes(*offset));
    Some(Part { hash, length, offset, data })
}

/// The segments of a JPEG before its image data: what marks each, and what
/// it holds.
fn segments(bytes: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = bytes.strip_prefix(&[0xFF, 0xD8]).unwrap_or_default();
    std::iter::from_fn(move || {
        let (&[prefix, marker, high, low], _) = rest.split_first_chunk()?;
        let end = 2 + usize::from(u16::from_be_bytes([high, low]));
        let body = rest.get(4..end).filter(|_| prefix == 0xFF && marker != START_OF_SCAN)?;
        rest = rest.get(end..)?;
        Some((marker, body))
    })
}
