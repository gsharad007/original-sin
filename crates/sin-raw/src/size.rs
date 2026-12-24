//! How big a raw file's picture is, told without decoding it.

use super::DNG_VERSION;
use super::camera::{crop_size, said};
use super::tiff::{self, Ifd};

const WIDTH: u16 = 256;
const HEIGHT: u16 = 257;

/// How many pixels a raw file's picture has across and down, before it is
/// turned as the file says: what the camera says of the photo, or else the
/// size of the largest picture in the file.
#[must_use]
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let found = tiff::directories(bytes).unwrap_or_default();
    let is_dng = found.first().is_some_and(|main| main.has(DNG_VERSION));
    let said = if is_dng { None } else { said::size(bytes, &found) };
    let kept = found.iter().filter_map(size_of);
    let (across, down) = said.or_else(|| kept.max_by_key(|&(w, h)| w.saturating_mul(h)))?;
    Some((u32::try_from(across).ok()?, u32::try_from(down).ok()?))
}

/// How big the picture in a directory is, as far as it is to be shown.
fn size_of(ifd: &Ifd<'_>) -> Option<(usize, usize)> {
    crop_size(ifd).or_else(|| ifd.pair(WIDTH, HEIGHT))
}

#[cfg(test)]
mod tests;
