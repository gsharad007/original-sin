//! What a raw file says of its photo, where an Exif reader would not find
//! it: Canon's CR3 has a TIFF for each part, in boxes; Fujifilm's RAF and
//! Panasonic's RW2 say most in the JPEG they carry; and Olympus's ORF is
//! TIFF under a mark of its own. All of them are given as plain TIFF.

use std::ops::Range;

use sin_cast::SaturatingFrom;

use super::camera::{cr3, said};
use super::tiff::{self, Order};

/// The tags that lead from the first directory to the Exif and the place.
const EXIF: u16 = 34665;
const GPS: u16 = 34853;
/// How long a directory's entries are.
const ENTRY: usize = 12;

/// The details of a raw file that is no plain TIFF, as one an Exif reader
/// takes; none for any other file.
#[must_use]
pub fn details(bytes: &[u8]) -> Option<Vec<u8>> {
    let whole = said::jpeg(bytes).and_then(said::exif_in);
    whole.map(<[u8]>::to_vec).or_else(|| canon(bytes)).or_else(|| marked(bytes))
}

/// A TIFF under a maker's mark, under TIFF's own.
fn marked(bytes: &[u8]) -> Option<Vec<u8>> {
    let plain = match tiff::header(bytes)?.0 {
        Order::Little => b"II*\0",
        Order::Big => b"MM\0*",
    };
    (!bytes.starts_with(plain)).then(|| [plain, bytes.get(4..)?].concat().into())?
}

/// The parts of a CR3's details in one TIFF.
fn canon(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut joined = Joined(b"II*\0\0\0\0\0".to_vec());
    let mut part = |kind| joined.add(cr3::part(bytes, kind)?);
    let main = part(*b"CMT1")?;
    let leads = [part(*b"CMT2").map(|at| (EXIF, at)), part(*b"CMT4").map(|at| (GPS, at))];
    let leads: Vec<_> = leads.into_iter().flatten().collect();
    joined.led_by(main, &leads)
}

/// Little-endian TIFFs, one after another in one.
struct Joined(Vec<u8>);

impl Joined {
    /// Adds a TIFF, its values' places counted from the start of the whole;
    /// where its first directory is now.
    fn add(&mut self, tiff: &[u8]) -> Option<usize> {
        let (base, (order, first)) = (self.0.len(), tiff::header(tiff)?);
        let own = (order == Order::Little).then(|| entries(tiff, first))??;
        let mut moved = tiff.to_vec();
        for entry in moved.get_mut(own)?.as_chunks_mut().0 {
            move_on(entry, base);
        }
        self.0.append(&mut moved);
        Some(base + first)
    }

    /// The whole, with a copy of the directory at `main` that also leads
    /// to others as the first.
    fn led_by(mut self, main: usize, leads: &[(u16, usize)]) -> Option<Vec<u8>> {
        let own = self.0.get(entries(&self.0, main)?)?.to_vec();
        let first = u32::saturating_from(self.0.len());
        let count = u16::saturating_from(own.len() / ENTRY + leads.len());
        self.0.get_mut(4..8)?.copy_from_slice(&first.to_le_bytes());
        self.0.extend(count.to_le_bytes());
        self.0.extend(own);
        self.0.extend(leads.iter().flat_map(|&lead| leading(lead)));
        self.0.extend([0; 4]);
        Some(self.0)
    }
}

/// Where the entries of the directory at `at` are.
fn entries(tiff: &[u8], at: usize) -> Option<Range<usize>> {
    let count = usize::from(Order::Little.u16(tiff, at)?);
    Some(at + 2..at + 2 + count * ENTRY)
}

/// Adds `base` to the place of an entry's values, unless they are so short
/// that the entry holds them.
fn move_on(entry: &mut [u8; ENTRY], base: usize) {
    let width = Order::Little.u16(entry, 2).and_then(tiff::width).unwrap_or_default();
    let count = Order::Little.u32(entry, 4).map(usize::saturating_from).unwrap_or_default();
    let place = Order::Little.u32(entry, 8).unwrap_or_default();
    if count.saturating_mul(width) > 4 {
        let moved = place.saturating_add(u32::saturating_from(base));
        entry.last_chunk_mut().into_iter().for_each(|last| *last = moved.to_le_bytes());
    }
}

/// An entry that leads to the directory at a place: one number of four
/// bytes.
fn leading((tag, at): (u16, usize)) -> impl Iterator<Item = u8> {
    let place = u32::saturating_from(at).to_le_bytes();
    tag.to_le_bytes().into_iter().chain([4, 0, 1, 0, 0, 0]).chain(place)
}

#[cfg(test)]
mod tests;
