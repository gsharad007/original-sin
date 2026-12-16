//! The first frame of an animated AVIF's track, for a file that keeps no
//! still picture beside it. libavif and ffmpeg both keep one, so this is
//! seldom needed.
//!
//! The first AV1 track that is not another's alpha is read: its first
//! sample starts its first chunk, and is as long as `stsz` says. Its
//! colour description is in its sample entry. Turns a track's matrix may
//! give are not read.

use crate::boxes::{Properties, boxes, child, long};

/// The bytes of the first frame and what the track says of its colours.
pub(super) fn first(file: &[u8]) -> Option<(Vec<u8>, Properties)> {
    let moov = child(file, *b"moov")?;
    let tracks = boxes(moov).filter(|(kind, _)| kind == b"trak").map(|(_, trak)| trak);
    tracks
        .filter(|trak| child(trak, *b"tref").is_none_or(|tref| child(tref, *b"auxl").is_none()))
        .find_map(|trak| frame(file, trak))
}

fn frame(file: &[u8], trak: &[u8]) -> Option<(Vec<u8>, Properties)> {
    let stbl = [*b"mdia", *b"minf", *b"stbl"].into_iter().try_fold(trak, child)?;
    let properties = entry(child(stbl, *b"stsd")?)?;
    Some((file.get(first_sample(stbl)?)?.to_vec(), properties))
}

/// Where the first sample lies in the file.
fn first_sample(stbl: &[u8]) -> Option<std::ops::Range<usize>> {
    let length = usize::try_from(first_size(child(stbl, *b"stsz")?)?).ok()?;
    let start = usize::try_from(first_offset(stbl)?).ok()?;
    Some(start..start.checked_add(length)?)
}

/// The first sample's size: the size every sample shares, else the first
/// listed.
fn first_size(stsz: &[u8]) -> Option<u32> {
    match long(stsz, 4)? {
        0 => long(stsz, 12),
        all => Some(all),
    }
}

/// Where the first chunk starts, from the 32-bit or the 64-bit table.
fn first_offset(stbl: &[u8]) -> Option<u64> {
    match (child(stbl, *b"stco"), child(stbl, *b"co64")) {
        (Some(stco), _) => Some(u64::from(long(stco, 8)?)),
        (None, Some(co64)) => Some(u64::from(long(co64, 8)?) << 32 | u64::from(long(co64, 12)?)),
        (None, None) => None,
    }
}

/// The colour description of the first sample entry, if it is AV1's.
fn entry(stsd: &[u8]) -> Option<Properties> {
    let (kind, body) = boxes(stsd.get(8..)?).next()?;
    (kind == *b"av01").then_some(())?;
    // WHY: a visual sample entry's own fields take 78 bytes; its boxes follow
    let mut properties = Properties::default();
    for found in boxes(body.get(78..)?) {
        if found.0 == *b"colr" {
            properties.take(found);
        }
    }
    Some(properties)
}
