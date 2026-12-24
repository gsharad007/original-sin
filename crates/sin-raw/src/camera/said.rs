//! What a camera's raw file says of its photo, wherever its maker keeps
//! it.

use super::super::ORIENTATION;
use super::super::tiff::{self, Ifd, Order};
use super::{cr3, exif_of, fuji, panasonic};

/// How many pixels the picture has across and down, in the Exif.
const ACROSS: u16 = 40962;
const DOWN: u16 = 40963;

/// How a raw file that is no TIFF says its picture is turned.
pub(crate) fn orientation(bytes: &[u8]) -> Option<u64> {
    let exif = cr3::part(bytes, *b"CMT1").or_else(|| exif_in(jpeg(bytes)?))?;
    tiff::directories(exif)?.first()?.number_at(ORIENTATION, 0)
}

/// The JPEG a RAF or an RW2 carries, whose Exif says the most of the photo.
pub(crate) fn jpeg(bytes: &[u8]) -> Option<&[u8]> {
    if fuji::is_raf(bytes) {
        fuji::jpeg(bytes)
    } else {
        panasonic::is_rw2(bytes).then(|| panasonic::jpeg(bytes))?
    }
}

/// The Exif of a JPEG that starts with it.
pub(crate) fn exif_in(jpeg: &[u8]) -> Option<&[u8]> {
    let length = usize::from(Order::Big.u16(jpeg, 4)?);
    jpeg.starts_with(b"\xff\xd8\xff\xe1")
        .then(|| jpeg.get(6..4 + length))??
        .strip_prefix(b"Exif\0\0")
}

/// How big the camera says the picture is, before it is turned.
pub(crate) fn size(bytes: &[u8], found: &[Ifd<'_>]) -> Option<(usize, usize)> {
    if fuji::is_raf(bytes) {
        return fuji::size(bytes);
    }
    if let Some(exif) = cr3::part(bytes, *b"CMT2") {
        return tiff::directories(exif)?.first()?.pair(ACROSS, DOWN);
    }
    let main = found.first()?;
    let shown = panasonic::is_rw2(bytes).then(|| panasonic::area(main)).flatten();
    shown.map(|(_, size)| size).or_else(|| exif_of(bytes, main)?.pair(ACROSS, DOWN))
}
