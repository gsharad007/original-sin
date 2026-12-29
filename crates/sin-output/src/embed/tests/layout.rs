//! What a copy says is laid out as each kind of file says it is, so that
//! programs that read by the rules find it.

use std::io::Cursor;

use image::{ImageDecoder as _, ImageReader};

use super::*;

/// The packet, as a reader that goes by the file's own structure finds it.
fn found(bytes: &[u8]) -> Option<Vec<u8>> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().expect("read");
    reader.into_decoder().expect("a picture").xmp_metadata().expect("read")
}

/// A copy of this kind with captions of an even and an odd length, and
/// the packet of each.
fn copies(format: Format) -> [(Vec<u8>, String); 2] {
    let (plain, making) = (picture(format), made_from(1));
    ["Low", "High"].map(|words| {
        let said = captioned(words);
        let made = embed(&plain, Some(&said), &making).expect("embedded");
        (made, xmp::telling(Some(&said), &making))
    })
}

#[test]
fn readers_that_go_by_the_rules_find_the_packet() {
    for format in [Format::Jpeg { quality: 90 }, Format::Png, Format::WebP] {
        for (made, packet) in copies(format) {
            assert!(found(&made).as_deref() == Some(packet.as_bytes()), "{format:?}");
        }
    }
}

#[test]
fn a_webp_says_how_long_it_is_and_pads_each_part() {
    for (made, _) in copies(Format::WebP) {
        let size = u32::from_le_bytes(made[4..8].try_into().expect("four"));
        assert_eq!(usize::try_from(size).expect("small"), made.len() - 8);
        assert_eq!(made.len() % 2, 0);
    }
}

/// The number at `at`, little end first.
fn long(bytes: &[u8], at: usize) -> usize {
    let four = bytes[at..at + 4].try_into().expect("four");
    usize::try_from(u32::from_le_bytes(four)).expect("small")
}

/// The first directory of a TIFF: where it is, the tag, kind, length and
/// value of each entry, and where the next is.
fn directory(tiff: &[u8]) -> (usize, Vec<[usize; 4]>, usize) {
    let short = |at: usize| usize::from(u16::from_le_bytes([tiff[at], tiff[at + 1]]));
    let start = long(tiff, 4);
    let entry = |n: usize| start + 2 + 12 * n;
    let read = |at| [short(at), short(at + 2), long(tiff, at + 4), long(tiff, at + 8)];
    let entries = (0..short(start)).map(|n| read(entry(n))).collect();
    (start, entries, long(tiff, entry(short(start))))
}

#[test]
fn a_tiff_lists_the_packet_in_order_and_starts_everything_at_an_even_place() {
    let (_, plain, _) = directory(&picture(Format::Tiff));
    for (made, packet) in copies(Format::Tiff) {
        let (start, entries, next) = directory(&made);
        let own = entries.iter().find(|entry| entry[0] == 700).expect("the packet");
        assert_eq!(own[1..3], [1, packet.len()], "that many bytes");
        assert!(made[own[3]..].starts_with(packet.as_bytes()));
        assert_eq!((start % 2, own[3] % 2, next), (0, 0, 0));
        assert_eq!(made.len(), start + 6 + 12 * entries.len());
        assert!(entries.is_sorted());
        let others: Vec<_> = entries.into_iter().filter(|entry| entry[0] != 700).collect();
        assert_eq!(others, plain);
    }
}
