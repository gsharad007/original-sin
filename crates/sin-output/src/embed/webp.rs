//! WebP keeps its packet in an `XMP ` chunk of its RIFF file, and says so in
//! the flags of a `VP8X` chunk, which a simple file gains for it.

/// The `VP8X` flag that says the file holds a packet.
const XMP_FLAG: u8 = 0x04;
/// The same, with the one that says the picture has see-through parts.
const XMP_AND_ALPHA: u8 = 0x14;
/// The byte a lossless picture's data starts with.
const LOSSLESS: u8 = 0x2F;

/// The file, which holds nothing but one lossless picture, with the packet
/// after that.
pub(super) fn with(bytes: &[u8], packet: &str) -> Option<Vec<u8>> {
    let picture = bytes.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WEBP")?;
    let data = picture.strip_prefix(b"VP8L")?.get(4..)?;
    let body =
        [chunk(*b"VP8X", &header(data)?)?, picture.to_vec(), chunk(*b"XMP ", packet.as_bytes())?];
    let body = body.concat();
    let size = u32::try_from(body.len() + 4).ok()?;
    Some([b"RIFF", &size.to_le_bytes()[..], b"WEBP", &body].concat())
}

/// The `VP8X` chunk's data: the picture's size and whether it has
/// see-through parts, from the start of the picture's own data.
fn header(data: &[u8]) -> Option<Vec<u8>> {
    let bits = data.strip_prefix(&[LOSSLESS])?.first_chunk()?;
    let bits = u32::from_le_bytes(*bits);
    let flags = if (bits >> 28) & 1 == 1 { XMP_AND_ALPHA } else { XMP_FLAG };
    let [width, height] = [bits & 0x3FFF, (bits >> 14) & 0x3FFF].map(u32::to_le_bytes);
    Some([&[flags, 0, 0, 0], width.get(..3)?, height.get(..3)?].concat())
}

/// A chunk holding `data`, padded to an even length.
fn chunk(kind: [u8; 4], data: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(data.len()).ok()?;
    let padding: &[u8] = if data.len() % 2 == 1 { &[0] } else { &[] };
    Some([&kind[..], &size.to_le_bytes(), data, padding].concat())
}
