use super::super::tests::CodedHeader;
use super::*;
use crate::scene::BAYER;

fn whole() -> CodedHeader {
    CodedHeader { size: (400, 300), tile: (400, 300), marks: [14, 0x40, 0x03], lengths: 0 }
}

#[test]
fn a_header_gives_the_size_bits_filter_and_levels() {
    let header = Header::read(&whole().bytes()).expect("a header");
    assert_eq!(
        (header.size, header.bits, header.pattern, header.levels),
        ((400, 300), 14, BAYER, 3)
    );
    let turned = CodedHeader { marks: [14, 0x43, 0], ..whole() };
    let pattern = Header::read(&turned.bytes()).map(|header| header.pattern);
    assert_eq!(pattern, Some(Pattern::Bayer([[2, 1], [1, 0]])));
}

#[test]
fn headers_the_decoder_cannot_take_are_refused() {
    let refused = |header: CodedHeader| Header::read(&header.bytes()).is_none();
    let marked = |marks: [u8; 3]| refused(CodedHeader { marks, ..whole() });
    assert!(marked([14, 0x30, 3]) && marked([14, 0x44, 3]), "not four places of a filter");
    assert!(marked([14, 0x40, 0x13]) && marked([14, 0x40, 4]), "coded otherwise, or halved more");
    assert!(marked([7, 0x40, 3]) && marked([17, 0x40, 3]));
    let sized = |size: (u32, u32), tile: (u32, u32)| refused(CodedHeader { size, tile, ..whole() });
    assert!(sized((401, 300), (401, 300)) && sized((0, 300), (400, 300)));
    assert!(sized((40_000, 300), (40_000, 300)) && sized((400, 300), (200, 300)));
    let cut = CodedHeader { tile: (200, 300), marks: [14, 0x40, 0], ..whole() };
    assert!(!refused(cut), "tiles, but without loss");
    assert!(Header::read(&whole().bytes()[..20]).is_none());
}

#[test]
fn a_picture_far_bigger_than_its_data_could_hold_is_refused() {
    let header = Header::read(&whole().bytes()).expect("a header");
    assert!(header.fits(&[0; 469]) && !header.fits(&[0; 468]), "400 by 300 readings");
    let vast = CodedHeader { size: (32_000, 32_000), tile: (32_000, 32_000), ..whole() };
    let vast = Header::read(&vast.bytes()).expect("a header");
    assert!(!vast.fits(&vec![0; 8_000_000]), "more than any sensor has");
}

#[test]
fn tiles_are_as_big_as_is_left() {
    let cut = CodedHeader { tile: (240, 200), marks: [14, 0x40, 0], ..whole() };
    let header = Header::read(&cut.bytes()).expect("a header");
    let parts = [0, 1, 2, 3].map(|index| header.part(index));
    let expected = [
        ((0, 0), (120, 100)),
        ((240, 0), (80, 100)),
        ((0, 200), (120, 50)),
        ((240, 200), (80, 50)),
    ];
    assert_eq!(parts, expected);
}

/// A tile's steps, and each of its bands' data.
type Found = (Vec<u8>, Vec<Vec<u8>>);

/// The list of lengths with some data after it, read as tiles.
fn tiles(list: &[u8], data: &[u8]) -> Option<Vec<Found>> {
    let lengths = u32::try_from(list.len()).ok()?;
    let header = Header::read(&CodedHeader { lengths, ..whole() }.bytes())?;
    let bytes = [list, data].concat();
    let bands = |tile: &Tile<'_>| -> Vec<Vec<u8>> {
        tile.planes.iter().flat_map(|plane| &plane.bands).map(|band| band.data.to_vec()).collect()
    };
    let tiles = header.tiles(&bytes)?;
    Some(tiles.iter().map(|tile| (tile.steps.to_vec(), bands(tile))).collect())
}

#[test]
fn the_older_lengths_find_each_band_and_its_step() {
    let list = [
        &[0xff, 0x01, 0, 8, 0, 0, 0, 5, 0, 0, 0, 0][..],
        &[0xff, 0x02, 0, 8, 0, 0, 0, 5, 0, 0, 0, 0],
        &[0xff, 0x03, 0, 8, 0, 0, 0, 3, 0x08, 0x20, 0, 1],
        &[0xff, 0x03, 0, 8, 0, 0, 0, 2, 0, 0x20, 0, 0],
    ];
    assert_eq!(
        tiles(&list.concat(), b"abcde"),
        Some(vec![(vec![], vec![b"ab".to_vec(), b"de".to_vec()])])
    );
    let step = |start, changing| Step::Own { start, changing };
    assert_eq!(older(&list[2][4..]), Some((1, step(4, true))));
    assert_eq!(older(&list[3][4..]), Some((0, step(4, false))));
}

#[test]
fn the_newer_lengths_may_put_steps_before_a_tiles_bands() {
    let tile = [0xff, 0x11, 0, 16, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 0];
    let plane = [0xff, 0x12, 0, 8, 0, 0, 0, 4, 0x08, 0, 0, 0];
    let band = [0xff, 0x13, 0, 16, 0, 0, 0, 4, 0, 0, 0, 9, 0, 0, 0, 5, 0, 1, 0, 0];
    let list = [&tile[..], &plane, &band, &tile, &plane, &band].concat();
    let one = |steps: &[u8], band: &[u8]| (steps.to_vec(), vec![band.to_vec()]);
    assert_eq!(tiles(&list, b"st-abcdSTxABCD"), Some(vec![one(b"st", b"abc"), one(b"ST", b"ABC")]));
    assert_eq!(newer(&band[4..]), Some((1, Step::Shared { times: 9, plus: 5 })));
}

#[test]
fn lengths_that_make_no_sense_are_refused() {
    let tile = [0xff, 0x01, 0, 4, 0, 0, 0, 9];
    let band = [0xff, 0x03, 0, 8, 0, 0, 0, 9, 0, 0x20, 0, 0];
    let plane = |marks: u8| [0xff, 0x02, 0, 8, 0, 0, 0, 5, marks, 0, 0, 0];
    assert_eq!(tiles(&[&tile[..], &plane(0), &band].concat(), b"abc"), None, "past the end");
    assert_eq!(tiles(&[&tile[..], &plane(2)].concat(), b"abc"), None, "readings kept rounded");
    assert_eq!(tiles(&plane(0), b"abc"), None, "a plane of no tile");
    assert_eq!(tiles(&[&tile[..], &band].concat(), b"abcdefghijkl"), None, "a band of no plane");
    assert_eq!(tiles(&[0xff, 0x07, 0, 0], b"abc"), None, "an unknown mark");
}
