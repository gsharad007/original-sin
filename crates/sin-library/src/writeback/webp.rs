//! WebP keeps its packet in an `XMP ` chunk of its RIFF file, and says so in
//! the flags of its `VP8X` chunk, which a simple file gains for it.

use super::Make;

/// The `VP8X` flag that says the file holds a packet.
const XMP_FLAG: u8 = 0x04;
/// The `VP8X` flag that says the picture has see-through parts.
const ALPHA_FLAG: u8 = 0x10;
/// The chunks the packet goes after, when the file has none yet.
const BEFORE: [&[u8; 4]; 8] =
    [b"VP8X", b"ICCP", b"ANIM", b"ANMF", b"ALPH", b"VP8 ", b"VP8L", b"EXIF"];
const UNREADABLE: &str = "it is not a WebP file this app can read";

/// Whether the bytes are a WebP file.
pub(super) fn is_webp(bytes: &[u8]) -> bool {
    bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

/// One chunk: its kind, where it starts, how much it holds, and where it
/// ends, its padding byte included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chunk {
    kind: [u8; 4],
    start: usize,
    size: usize,
    end: usize,
}

impl Chunk {
    fn data(self, bytes: &[u8]) -> &[u8] {
        bytes.get(self.start + 8..self.start + 8 + self.size).unwrap_or_default()
    }

    fn whole(self, bytes: &[u8]) -> &[u8] {
        bytes.get(self.start..self.end).unwrap_or_default()
    }
}

/// Every chunk of the RIFF file, and where the file says it ends.
fn chunks(bytes: &[u8]) -> Option<(Vec<Chunk>, usize)> {
    let end = riff_end(bytes)?;
    let mut found = Vec::new();
    let mut at = 12;
    while at < end {
        let chunk = chunk_at(bytes, at).filter(|chunk| chunk.end <= end)?;
        at = chunk.end;
        found.push(chunk);
    }
    Some((found, end))
}

/// Where the RIFF container ends, if the file is a WebP that holds it all.
fn riff_end(bytes: &[u8]) -> Option<usize> {
    let end = usize::try_from(le_u32(bytes, 4)?).ok()?.checked_add(8)?;
    (is_webp(bytes) && end <= bytes.len()).then_some(end)
}

/// The chunk that starts at `at`, with its padding to an even length.
fn chunk_at(bytes: &[u8], at: usize) -> Option<Chunk> {
    let kind = bytes.get(at..at + 4)?.try_into().ok()?;
    let size = usize::try_from(le_u32(bytes, at + 4)?).ok()?;
    let end = at.checked_add(8)?.checked_add(size)?.checked_add(size & 1)?;
    Some(Chunk { kind, start: at, size, end })
}

/// The little-endian 32-bit number at `at`.
fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The file with the packet `make` gives in its `XMP ` chunk, or `None` if
/// it already says the same.
pub(super) fn rewrite(bytes: &[u8], make: Make<'_>) -> Result<Option<Vec<u8>>, String> {
    let (found, end) = chunks(bytes).ok_or(UNREADABLE)?;
    let old = found.iter().copied().find(|chunk| &chunk.kind == b"XMP ");
    let existing = old.map(|chunk| std::str::from_utf8(chunk.data(bytes))).transpose();
    let existing = existing.map_err(|_| "its details are not text")?;
    let packet = make(existing);
    if existing == Some(packet.as_str()) {
        return Ok(None);
    }
    let body = body(bytes, &found, (old, &packet))?;
    let size = u32::try_from(body.len() + 4).map_err(|_| "the file would be too big")?;
    let tail = bytes.get(end..).ok_or(UNREADABLE)?;
    let out = [b"RIFF", &size.to_le_bytes()[..], b"WEBP", &body, tail].concat();
    check(bytes, &out, &packet)?;
    Ok(Some(out))
}

/// The chunks of the new file: the header saying it holds a packet, then
/// the old ones in order with the packet where the old one was, or after
/// the picture and its Exif.
fn body(
    bytes: &[u8],
    found: &[Chunk],
    (old, packet): (Option<Chunk>, &str),
) -> Result<Vec<u8>, String> {
    let place = old.map_or_else(
        || found.iter().rposition(|chunk| BEFORE.contains(&&chunk.kind)).map_or(0, |at| at + 1),
        |old| found.iter().position(|&chunk| chunk == old).unwrap_or_default(),
    );
    let mut body = chunk(*b"VP8X", &header(found, bytes)?)?;
    for (at, chunk) in found.iter().enumerate() {
        if at == place {
            body.extend(self::chunk(*b"XMP ", packet.as_bytes())?);
        }
        if !matches!(&chunk.kind, b"VP8X" | b"XMP ") {
            body.extend_from_slice(chunk.whole(bytes));
        }
    }
    if place == found.len() {
        body.extend(chunk(*b"XMP ", packet.as_bytes())?);
    }
    Ok(body)
}

/// The `VP8X` chunk's data, saying the file holds a packet: the file's own
/// with the flag set, or one made for a simple file from its picture.
fn header(found: &[Chunk], bytes: &[u8]) -> Result<Vec<u8>, String> {
    let first = found.first().copied().ok_or(UNREADABLE)?;
    if &first.kind == b"VP8X" {
        let mut data = first.data(bytes).to_vec();
        *data.first_mut().ok_or(UNREADABLE)? |= XMP_FLAG;
        return Ok(data);
    }
    let (width, height, alpha) = canvas(first.kind, first.data(bytes)).ok_or(UNREADABLE)?;
    let mut data = vec![XMP_FLAG | if alpha { ALPHA_FLAG } else { 0 }, 0, 0, 0];
    data.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    data.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    Ok(data)
}

/// A simple file's picture size, and whether it has see-through parts,
/// from the start of its `VP8 ` or `VP8L` data.
fn canvas(kind: [u8; 4], data: &[u8]) -> Option<(u32, u32, bool)> {
    match &kind {
        b"VP8 " => lossy_canvas(data),
        b"VP8L" => lossless_canvas(data),
        _ => None,
    }
}

/// The width and height a VP8 key frame gives, after its start code.
fn lossy_canvas(data: &[u8]) -> Option<(u32, u32, bool)> {
    (data.get(3..6) == Some(&[0x9D, 0x01, 0x2A])).then_some(())?;
    let side = |at: usize| {
        Some(u32::from(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]) & 0x3FFF))
    };
    Some((side(6)?, side(8)?, false)).filter(|&(w, h, _)| w > 0 && h > 0)
}

/// The width, height and transparency a VP8L header gives, after its
/// signature.
fn lossless_canvas(data: &[u8]) -> Option<(u32, u32, bool)> {
    (data.first() == Some(&0x2F)).then_some(())?;
    let bits = le_u32(data, 1)?;
    Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1, (bits >> 28) & 1 == 1))
}

/// A chunk holding `data`, padded to an even length.
fn chunk(kind: [u8; 4], data: &[u8]) -> Result<Vec<u8>, String> {
    let size = u32::try_from(data.len()).map_err(|_| "there is too much to say")?;
    let mut chunk = [&kind[..], &size.to_le_bytes(), data].concat();
    if data.len() % 2 == 1 {
        chunk.push(0);
    }
    Ok(chunk)
}

/// Whether the new file holds every chunk of the old one but its header
/// and packet, unchanged and in order, the old header with only the
/// packet's flag set, and the packet.
fn check(bytes: &[u8], out: &[u8], packet: &str) -> Result<(), String> {
    const DIFFERED: &str = "the new file's picture differed";
    let (old, old_end) = chunks(bytes).ok_or(DIFFERED)?;
    let (new, new_end) = chunks(out).ok_or(DIFFERED)?;
    let written = header_of(&new, out).filter(|h| h.len() == 10).and_then(<[u8]>::split_first);
    let (flags, rest) = written.filter(|(flags, _)| *flags & XMP_FLAG != 0).ok_or(DIFFERED)?;
    let kept = header_of(&old, bytes).is_none_or(|old| {
        old.split_first().is_some_and(|(was, before)| was | XMP_FLAG == *flags && before == rest)
    });
    let packets: Vec<&[u8]> =
        new.iter().filter(|c| &c.kind == b"XMP ").map(|c| c.data(out)).collect();
    let same = kept
        && others(&old, bytes).eq(others(&new, out))
        && packets == [packet.as_bytes()]
        && matches!((bytes.get(old_end..), out.get(new_end..)), (Some(a), Some(b)) if a == b);
    same.then_some(()).ok_or_else(|| DIFFERED.to_owned())
}

/// The `VP8X` chunk's data, if the file has one.
fn header_of<'a>(found: &[Chunk], bytes: &'a [u8]) -> Option<&'a [u8]> {
    found.first().filter(|c| &c.kind == b"VP8X").map(|c| c.data(bytes))
}

/// The chunks other than the header and the packet, whole.
fn others<'a>(found: &'a [Chunk], bytes: &'a [u8]) -> impl Iterator<Item = &'a [u8]> {
    let kept = found.iter().filter(|c| !matches!(&c.kind, b"VP8X" | b"XMP "));
    kept.map(|c| c.whole(bytes))
}

#[cfg(test)]
mod tests;
