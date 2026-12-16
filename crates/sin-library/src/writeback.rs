//! Writing a photo's details into the photo itself, when the user asks
//! for it, so other programs see its stars, tags and caption.
//!
//! A JPEG keeps its XMP packet in an `APP1` segment, a PNG in an `iTXt`
//! chunk, a WebP in an `XMP ` chunk, a TIFF in tag 700 and a HEIC or AVIF
//! photo in an item of its `meta` box. What the packet already held is
//! kept, apart from the properties this app manages. The picture's own data
//! is never touched: the new file is checked to hold the same picture bytes
//! before it replaces the old one, and it keeps the old one's times.

use std::fs::{self, File};
use std::path::Path;

use sin_catalog::{Meta, xmp};
use sin_core::ContentHash;
use sin_engine::{Rewritten, hash_of};

use crate::embed::crc32;

mod heif;
mod tiff;
mod webp;

/// The kinds of photo details are written into, by extension. Raw files
/// are left alone: their makers' programs do not expect others to write
/// in them.
pub const WRITABLE: [&str; 10] =
    ["jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif", "hif", "avif"];

/// Makes the packet to put in a file from the one already there.
type Make<'a> = &'a dyn Fn(Option<&str>) -> String;

/// Room left in a packet written where it could grow in place, as the XMP
/// specification suggests, so the next change fits where it is.
const ROOM: usize = 2048;

const JPEG_XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_XMP: &[u8] = b"XML:com.adobe.xmp\0";
const SOS: u8 = 0xDA;
const APP0: u8 = 0xE0;
const APP1: u8 = 0xE1;

/// What other programs understand of what the user said about a photo:
/// not its edits, which only this app draws, nor its turn, which the
/// camera's own orientation already says.
fn shared(meta: &Meta) -> Meta {
    Meta {
        rating: meta.rating,
        label: meta.label,
        tags: meta.tags.clone(),
        caption: meta.caption.clone(),
        place: meta.place,
        people: meta.people.clone(),
        taken: meta.taken,
        creator: meta.creator.clone(),
        copyright: meta.copyright.clone(),
        ..Meta::default()
    }
}

/// Writes `meta` into the photo at `relative`, and says whether it did.
///
/// Only a photo of a kind in [`WRITABLE`] whose details differ is written.
/// Before the photo is
/// replaced, its new hash is kept in the scan cache `scans` against
/// `first`, the hash the library knows it by.
///
/// # Errors
///
/// Fails when the photo cannot be read or written.
pub fn write_into(
    root: &Path,
    relative: &Path,
    meta: &Meta,
    (first, scans): (ContentHash, Option<&Path>),
) -> Result<bool, String> {
    let path = root.join(relative);
    let fail = |why: &dyn std::fmt::Display| format!("{}: {why}", relative.display());
    if !is_writable(relative) {
        return Err(fail(&"details are not written into this kind of file"));
    }
    let bytes = fs::read(&path).map_err(|e| fail(&e))?;
    let Some(rewritten) = rewrite(&bytes, &shared(meta)).map_err(|e| fail(&e))? else {
        return Ok(false);
    };
    let old = fs::metadata(&path).map_err(|e| fail(&e))?;
    if old.permissions().readonly() {
        return Err(fail(&"the file is read-only"));
    }
    if let Some(scans) = scans {
        Rewritten::remember(scans, hash_of(&rewritten), first).map_err(|e| fail(&e))?;
    }
    replace_keeping_times(&path, &rewritten, &old).map_err(|e| fail(&e))?;
    Ok(true)
}

/// Writes `bytes` beside `path`, gives them its times, then puts them in
/// its place, so a crash leaves either the old photo or the new one.
fn replace_keeping_times(path: &Path, bytes: &[u8], old: &fs::Metadata) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let partial = path.with_file_name(format!(".{name}.partial"));
    let written = (|| {
        fs::write(&partial, bytes)?;
        let file = File::options().write(true).open(&partial)?;
        file.set_times(times(old))?;
        file.sync_all()
    })();
    if let Err(error) = written {
        drop(fs::remove_file(&partial));
        return Err(error);
    }
    fs::rename(&partial, path)
}

/// The old file's modification time, and on Windows its creation time,
/// which Explorer shows.
fn times(old: &fs::Metadata) -> fs::FileTimes {
    let times =
        fs::FileTimes::new().set_modified(old.modified().unwrap_or_else(|_| crate::clock::now()));
    #[cfg(windows)]
    let times = {
        use std::os::windows::fs::FileTimesExt as _;
        old.created().map_or(times, |created| times.set_created(created))
    };
    times
}

/// Whether details are written into this kind of file, by its extension.
#[must_use]
pub fn is_writable(path: &Path) -> bool {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    extension.is_some_and(|extension| WRITABLE.contains(&extension.as_str()))
}

/// The picture with `meta` in its packet, or `None` if it is not a kind
/// details are written into, or already says the same.
///
/// # Errors
///
/// Fails when the picture's packet cannot be rebuilt.
pub fn rewrite(bytes: &[u8], meta: &Meta) -> Result<Option<Vec<u8>>, String> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes, meta)
    } else if bytes.starts_with(PNG_SIGNATURE) {
        png(bytes, meta)
    } else {
        other(bytes, &|existing| xmp::write(existing, meta))
    }
}

/// A WebP, TIFF or HEIF picture with the packet `make` gives, or `None` if
/// it is none of those, or already says the same.
fn other(bytes: &[u8], make: Make<'_>) -> Result<Option<Vec<u8>>, String> {
    if webp::is_webp(bytes) {
        webp::rewrite(bytes, make)
    } else if tiff::is_tiff(bytes) {
        tiff::rewrite(bytes, make)
    } else if heif::is_heif(bytes) {
        heif::rewrite(bytes, make)
    } else {
        Ok(None)
    }
}

/// A WebP, TIFF or HEIF copy with `packet` in it, in place of any it had,
/// or `None` if it is none of those or the packet cannot go in.
pub(crate) fn put(bytes: &[u8], packet: &str) -> Option<Vec<u8>> {
    other(bytes, &|_| packet.to_owned()).ok().flatten()
}

/// The packet with `room` spaces, in lines, before its end marker, or after
/// it if it has none.
fn padded(packet: &str, room: usize) -> Vec<u8> {
    let mut spaces: Vec<u8> =
        (0..room).map(|at| if at % 100 == 99 { b'\n' } else { b' ' }).collect();
    if let Some(last) = spaces.last_mut() {
        *last = b'\n';
    }
    let at = packet.rfind("<?xpacket end").unwrap_or(packet.len());
    let (head, tail) = packet.as_bytes().split_at(at);
    [head, &spaces, tail].concat()
}

/// The packet without the room left in it, to compare with another.
fn unpadded(text: &str) -> String {
    const CLOSE: &str = "</x:xmpmeta>";
    let text = text.trim_end_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    let (Some(close), Some(end)) = (text.rfind(CLOSE), text.rfind("<?xpacket end")) else {
        return text.to_owned();
    };
    let close = close + CLOSE.len();
    match (text.get(..close), text.get(close..end), text.get(end..)) {
        (Some(head), Some(between), Some(tail)) if between.trim().is_empty() => {
            format!("{head}\n{tail}")
        }
        _ => text.to_owned(),
    }
}

/// One segment of a JPEG before its image data: its marker and where it
/// starts and ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Segment {
    marker: u8,
    start: usize,
    end: usize,
}

/// The segments before the image data, and where the image data starts.
fn segments(bytes: &[u8]) -> Option<(Vec<Segment>, usize)> {
    let mut found = Vec::new();
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xFF => at += 1,
            SOS => return Some((found, at)),
            0xD8..=0xD9 | 0x01 | 0xD0..=0xD7 => return None,
            _ => {
                let segment = segment_at(bytes, marker, at)?;
                found.push(segment);
                at = segment.end;
            }
        }
    }
}

/// The segment whose `marker` is at `at`, if its length fits the file.
fn segment_at(bytes: &[u8], marker: u8, at: usize) -> Option<Segment> {
    let length = usize::from(u16::from_be_bytes([*bytes.get(at + 2)?, *bytes.get(at + 3)?]));
    let end = at + 2 + length;
    (length >= 2 && end <= bytes.len()).then_some(Segment { marker, start: at, end })
}

fn is_xmp(bytes: &[u8], segment: Segment) -> bool {
    segment.marker == APP1
        && bytes.get(segment.start + 4..segment.end).is_some_and(|body| body.starts_with(JPEG_XMP))
}

fn jpeg(bytes: &[u8], meta: &Meta) -> Result<Option<Vec<u8>>, String> {
    let (found, image) = segments(bytes).ok_or("it is not a JPEG this app can read")?;
    let old = found.iter().copied().find(|&segment| is_xmp(bytes, segment));
    let existing = old
        .map(|segment| bytes.get(segment.start + 4 + JPEG_XMP.len()..segment.end))
        .map(|body| body.ok_or("its details are cut short"))
        .transpose()?;
    let existing =
        existing.map(std::str::from_utf8).transpose().map_err(|_| "its details are not text")?;
    let packet = xmp::write(existing, meta);
    if existing == Some(packet.as_str()) {
        return Ok(None);
    }
    let (from, to) = jpeg_place(&found, old);
    let out = spliced(bytes, (from, to), &jpeg_segment(&packet)?)?;
    let (_, moved) = segments(&out).ok_or("the new file did not read back")?;
    if out.get(moved..) != bytes.get(image..) {
        return Err("the new file's picture differed".to_owned());
    }
    Ok(Some(out))
}

/// The file with the bytes from `from` up to `to` replaced by `put`.
fn spliced(bytes: &[u8], (from, to): (usize, usize), put: &[u8]) -> Result<Vec<u8>, String> {
    let (Some(head), Some(tail)) = (bytes.get(..from), bytes.get(to..)) else {
        return Err("its parts are not where they say they are".to_owned());
    };
    Ok([head, put, tail].concat())
}

/// An `APP1` segment holding `packet`, if it fits in one.
fn jpeg_segment(packet: &str) -> Result<Vec<u8>, String> {
    let length = u16::try_from(2 + JPEG_XMP.len() + packet.len())
        .map_err(|_| "there is too much to say to fit in the file")?;
    let mut segment = vec![0xFF, APP1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(JPEG_XMP);
    segment.extend_from_slice(packet.as_bytes());
    Ok(segment)
}

/// Where the packet goes: in place of the old one, else after the JFIF and
/// Exif segments that readers expect first.
fn jpeg_place(found: &[Segment], old: Option<Segment>) -> (usize, usize) {
    old.map_or_else(
        || {
            let leading = found.iter().take_while(|s| matches!(s.marker, APP0 | APP1));
            let at = leading.last().map_or(2, |segment| segment.end);
            (at, at)
        },
        |segment| (segment.start, segment.end),
    )
}

/// One PNG chunk: its kind and where it starts and ends, check included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chunk {
    kind: [u8; 4],
    start: usize,
    end: usize,
}

/// Every chunk, each with a sound check, up to and with `IEND`.
fn chunks(bytes: &[u8]) -> Option<Vec<Chunk>> {
    let mut found = Vec::new();
    let mut at = PNG_SIGNATURE.len();
    while found.last().is_none_or(|chunk: &Chunk| &chunk.kind != b"IEND") {
        let chunk = chunk_at(bytes, at)?;
        at = chunk.end;
        found.push(chunk);
    }
    Some(found)
}

/// The PNG chunk that starts at `at`, if whole and its check sum agrees.
fn chunk_at(bytes: &[u8], at: usize) -> Option<Chunk> {
    let length = usize::try_from(be_u32(bytes, at)?).ok()?;
    let end = at.checked_add(12)?.checked_add(length)?;
    let body = bytes.get(at + 4..end - 4)?;
    (crc32(body) == be_u32(bytes, end - 4)?).then_some(())?;
    Some(Chunk { kind: body.get(..4)?.try_into().ok()?, start: at, end })
}

/// The big-endian 32-bit number at `at`.
fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn png(bytes: &[u8], meta: &Meta) -> Result<Option<Vec<u8>>, String> {
    let found = chunks(bytes).ok_or("it is not a PNG this app can read")?;
    if found.first().map(|chunk| &chunk.kind) != Some(b"IHDR") {
        return Err("it is not a PNG this app can read".to_owned());
    }
    let old = found.iter().copied().find(|&chunk| is_xmp_chunk(bytes, chunk));
    let existing = old.map(|chunk| packet_of(chunk_data(bytes, chunk))).transpose()?;
    let packet = xmp::write(existing, meta);
    if existing == Some(packet.as_str()) {
        return Ok(None);
    }
    let header = found.first().map_or(PNG_SIGNATURE.len(), |chunk| chunk.end);
    let (from, to) = old.map_or((header, header), |chunk| (chunk.start, chunk.end));
    let out = spliced(bytes, (from, to), &png_chunk(&packet)?)?;
    let back = chunks(&out).ok_or("the new file did not read back")?;
    if others(&back, &out) != others(&found, bytes) {
        return Err("the new file's picture differed".to_owned());
    }
    Ok(Some(out))
}

/// An `iTXt` chunk holding `packet`, uncompressed.
fn png_chunk(packet: &str) -> Result<Vec<u8>, String> {
    let mut data = PNG_XMP.to_vec();
    // WHY: no compression, then no language and no translated keyword
    data.extend_from_slice(&[0, 0, 0, 0]);
    data.extend_from_slice(packet.as_bytes());
    let length = u32::try_from(data.len()).map_err(|_| "there is too much to say")?;
    let mut chunk = length.to_be_bytes().to_vec();
    chunk.extend_from_slice(b"iTXt");
    chunk.extend_from_slice(&data);
    let crc = crc32(chunk.get(4..).unwrap_or_default());
    chunk.extend_from_slice(&crc.to_be_bytes());
    Ok(chunk)
}

fn is_xmp_chunk(bytes: &[u8], chunk: Chunk) -> bool {
    &chunk.kind == b"iTXt" && chunk_data(bytes, chunk).starts_with(PNG_XMP)
}

/// A chunk's data, between its kind and its check; empty if the chunk
/// does not lie within `bytes`.
fn chunk_data(bytes: &[u8], chunk: Chunk) -> &[u8] {
    chunk.end.checked_sub(4).and_then(|end| bytes.get(chunk.start + 8..end)).unwrap_or_default()
}

/// Every chunk but the XMP packet, as it is in the file.
fn others<'a>(chunks: &[Chunk], bytes: &'a [u8]) -> Vec<&'a [u8]> {
    let kept = chunks.iter().filter(|&&chunk| !is_xmp_chunk(bytes, chunk));
    kept.map(|chunk| bytes.get(chunk.start..chunk.end).unwrap_or_default()).collect()
}

/// The packet in an XMP `iTXt` chunk's data, which this app reads only
/// when it is not compressed.
fn packet_of(data: &[u8]) -> Result<&str, String> {
    let Some([compressed, _method, rest @ ..]) = data.get(PNG_XMP.len()..) else {
        return Err("its details are cut short".into());
    };
    if *compressed != 0 {
        return Err("its details are compressed, which this app does not rewrite".into());
    }
    let mut parts = rest.splitn(3, |&byte| byte == 0);
    let (_language, _translated) = (parts.next(), parts.next());
    let text = parts.next().ok_or("its details are cut short")?;
    std::str::from_utf8(text).map_err(|_| "its details are not text".into())
}

#[cfg(test)]
mod tests;
