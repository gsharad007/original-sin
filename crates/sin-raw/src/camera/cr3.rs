//! Canon's CR3: a film-like container of boxes with a track for each
//! picture in it. The largest one coded Canon's own way is the sensor: a
//! picture of its own for each place of the colour filter, without loss
//! or, for the small C-RAW kind, as a wavelet (see `plane`).

use std::ops::Range;

use super::super::boxes::{CANON, boxes, inside, within};
use super::super::sensor::Readings;
use super::super::tiff::{self, Order};
use super::{Camera, canon};
use header::Header;

mod codes;
mod header;
mod lines;
mod plane;
mod steps;
mod wavelet;

pub(super) fn is_cr3(bytes: &[u8]) -> bool {
    bytes.get(4..12) == Some(b"ftypcrx ")
}

pub(super) fn read(bytes: &[u8]) -> Option<Camera> {
    let tracks = boxes(within(bytes, *b"moov")?).filter(|(kind, _)| kind == b"trak");
    let coded = tracks.filter_map(|(_, track)| coded(bytes, track));
    let (header, data) = coded.max_by_key(|(header, _)| header.size.0)?;
    let samples = plane::samples(&header.tiles(data)?, &header)?;
    let readings = Readings::new(header.size, header.pattern, samples)?;
    let note = part(bytes, *b"CMT3").and_then(tiff::directories);
    let area = note.as_ref().and_then(|note| canon::area(note.first()?));
    canon::lit(readings, area, header.bits)
}

/// A part of what the camera says of the photo: each is TIFF, in a box of
/// its own.
pub(crate) fn part(bytes: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    within(inside(within(bytes, *b"moov")?, CANON)?, kind)
}

/// The track's picture, if it is coded Canon's own way: its header and
/// its data.
fn coded<'a>(bytes: &'a [u8], track: &[u8]) -> Option<(Header, &'a [u8])> {
    let table = [*b"mdia", *b"minf", *b"stbl"].into_iter().try_fold(track, within)?;
    let picture = within(within(table, *b"stsd")?.get(8..)?, *b"CRAW")?;
    let header = Header::read(within(picture.get(82..)?, *b"CMP1")?)?;
    let data = bytes.get(place(table)?)?;
    header.fits(data).then_some((header, data))
}

/// Where in the file a track's data is, by the tables of its box.
fn place(table: &[u8]) -> Option<Range<usize>> {
    let start = Order::Big.u64(within(table, *b"co64")?, 8)?;
    let length = Order::Big.u32(within(table, *b"stsz")?, 12)?;
    let end = start.checked_add(length.into())?;
    Some(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
}

#[cfg(test)]
pub(crate) mod tests;
