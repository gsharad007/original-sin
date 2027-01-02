//! JPEGs coded coarse to fine, as many on the web are.
//!
//! Their first scan gives the level of each block, and others then add the
//! detail. An eighth of their size is made from the levels alone, so the
//! rest is cut out here, for the usual decoder to read far less.

use std::iter;

use memchr::memchr_iter;

const START: &[u8] = &[0xFF, 0xD8];
const END: &[u8] = &[0xFF, 0xD9];
const COARSE_TO_FINE: u8 = 0xC2;
const SCAN: u8 = 0xDA;

/// A file coded coarse to fine with only its scans of levels, if it is one.
pub(crate) fn only_levels(bytes: &[u8]) -> Option<Vec<u8>> {
    let pieces: Vec<_> = pieces(bytes.strip_prefix(START)?).collect();
    let is_coarse_to_fine = pieces.iter().any(|(marker, _)| *marker == COARSE_TO_FINE);
    let is_kept = |(marker, piece): &(u8, &[u8])| *marker != SCAN || gives_levels(piece);
    let kept = pieces.into_iter().filter(is_kept).map(|(_, piece)| piece);
    let whole: Vec<_> = iter::once(START).chain(kept).chain([END]).collect();
    is_coarse_to_fine.then(|| whole.concat())
}

/// Each segment by its marker, one that begins a scan with the coded picture
/// that follows it.
fn pieces(mut rest: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    iter::from_fn(move || {
        let padding = rest.iter().position(|byte| *byte != 0xFF)?.checked_sub(1)?;
        let next = rest.get(padding..)?;
        let (piece, after) = next.split_at_checked(length(next)?)?;
        rest = after;
        piece.get(1).map(|marker| (*marker, piece))
    })
}

/// How long the piece is that these bytes begin with; none at the end.
fn length(bytes: &[u8]) -> Option<usize> {
    let &[0xFF, marker, high, low, ..] = bytes else { return None };
    let end = 2 + usize::from(u16::from_be_bytes([high, low]));
    let coded = if marker == SCAN { coded(bytes.get(end..)?) } else { 0 };
    (!matches!(marker, 0x00 | 0xD0..=0xD9)).then_some(end + coded)
}

/// How many bytes there are up to the next marker that is no restart.
fn coded(data: &[u8]) -> usize {
    let is_marker = |at: &usize| !matches!(data.get(at + 1), Some(0x00 | 0xD0..=0xD7) | None);
    memchr_iter(0xFF, data).find(is_marker).unwrap_or(data.len())
}

/// Whether a scan is of the first frequency: that comes after how many
/// colours it has, and two bytes for each.
fn gives_levels(scan: &[u8]) -> bool {
    let first = scan.get(4).and_then(|colours| scan.get(5 + 2 * usize::from(*colours)));
    first == Some(&0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scale::jpeg_unturned;

    const PROGRESSIVE: &[u8] = include_bytes!("../../tests/fixtures/progressive.jpg");
    const HALVED: &[u8] = include_bytes!("../../tests/fixtures/halved.jpg");

    fn eighth(bytes: &[u8]) -> Option<Vec<u8>> {
        let mut decoder = jpeg_decoder::Decoder::new(bytes);
        assert_eq!(decoder.scale(1, 1).ok()?, (13, 8));
        decoder.decode().ok()
    }

    #[test]
    fn an_eighth_is_the_same_from_far_fewer_bytes() {
        let levels = only_levels(PROGRESSIVE).expect("coded coarse to fine");
        assert_eq!(eighth(&levels), eighth(PROGRESSIVE));
        assert!(eighth(&levels).is_some() && levels.len() * 4 < PROGRESSIVE.len() * 3);
        assert_eq!(only_levels(&levels).as_deref(), Some(&*levels), "nothing more to cut");
    }

    #[test]
    fn stray_bytes_before_a_marker_are_passed_over() {
        let table = PROGRESSIVE.windows(2).position(|two| two == [0xFF, 0xDB]).expect("a table");
        let (before, after) = PROGRESSIVE.split_at(table);
        let strayed = [before, &[0xFF, 0xFF], after].concat();
        assert_eq!(only_levels(&strayed), only_levels(PROGRESSIVE));
    }

    #[test]
    fn what_follows_the_picture_is_left_out() {
        let followed = [PROGRESSIVE, b"\0\x04more of it"].concat();
        assert_eq!(only_levels(&followed), only_levels(PROGRESSIVE));
    }

    #[test]
    fn other_files_are_left_to_others() {
        assert_eq!(only_levels(HALVED), None);
        assert_eq!(only_levels(b"no jpeg"), None);
        assert_eq!(only_levels(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn an_eighth_is_all_there_is_of_a_file_cut_short() {
        let cut = PROGRESSIVE.get(..PROGRESSIVE.len() * 3 / 4).expect("some");
        let size = |side| {
            let (small, _) = jpeg_unturned(cut, side)?;
            Some((small.width(), small.height()))
        };
        assert_eq!((size(12), size(13)), (Some((13, 8)), None), "it is 97 pixels wide");
    }
}
