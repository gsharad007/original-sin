use image::{ColorType, DynamicImage, GenericImageView};

use super::boxes::{Axis, Cicp, Properties, boxes, brands, fits, index_of};
use super::sound::sound;
use super::*;

// 64 × 48 gradients with a red block at the top left and a blue one at the
// bottom right. All but the last were saved by libavif 1.4 through Pillow.
/// The Exif orientation 6, which Pillow stores as a quarter turn (`irot`).
const TURNED: &[u8] = include_bytes!("../tests/fixtures/turned.avif");
/// The Exif orientation 5: a quarter turn, then a mirror (`imir`).
const FLIPPED: &[u8] = include_bytes!("../tests/fixtures/flipped.avif");
/// Coded 4:4:4 in video levels, the right half at half alpha, premultiplied.
const ALPHA: &[u8] = include_bytes!("../tests/fixtures/alpha.avif");
/// Grey, coded as luma alone (4:0:0).
const GREY: &[u8] = include_bytes!("../tests/fixtures/grey.avif");
/// From ffmpeg with libaom: 10 bits, 4:2:2, video levels, BT.709 matrix and
/// Display P3 primaries.
const DEEP: &[u8] = include_bytes!("../tests/fixtures/deep.avif");

/// Whether the pixel at `x`, `y` is within `within` levels of `wanted`, as
/// libavif decoded it.
fn near(image: &DynamicImage, (x, y): (u32, u32), wanted: [u8; 4], within: u8) -> bool {
    let found = image.get_pixel(x, y).0;
    found.iter().zip(wanted).all(|(&found, wanted)| found.abs_diff(wanted) <= within)
}

/// The picture in a file that decodes.
fn picture(file: &[u8]) -> DynamicImage {
    decode(file).expect("decodes").picture
}

#[test]
fn avif_files_are_known_by_their_brands_and_named_heif_too() {
    for file in [TURNED, FLIPPED, ALPHA, GREY, DEEP] {
        assert!(is_avif(file), "avif");
    }
    let named: Vec<&[u8; 4]> = brands(TURNED).collect();
    assert_eq!(named, [b"avif", b"avif", b"mif1", b"miaf", b"MA1B"], "mif1 is HEIF's");
    let heic = include_bytes!("../../sin-library/tests/fixtures/turned.heic");
    assert!(!is_avif(heic) && !is_avif(b"\xFF\xD8\xFF\xE0 a jpeg") && !is_avif(&[]));
}

#[test]
fn turns_and_mirrors_are_applied_as_libavif_reads_them() {
    let turned = picture(TURNED);
    assert_eq!(turned.dimensions(), (48, 64));
    assert!(near(&turned, (42, 6), [219, 30, 32, 255], 3), "the red top left turned right");
    assert!(near(&turned, (5, 58), [29, 40, 208, 255], 3));
    assert!(near(&turned, (24, 32), [136, 129, 119, 255], 3));
    let flipped = picture(FLIPPED);
    assert_eq!(flipped.dimensions(), (48, 64));
    assert!(near(&flipped, (6, 8), [219, 30, 30, 255], 3), "turned and mirrored back");
    assert!(near(&flipped, (42, 58), [29, 40, 208, 255], 3));
}

#[test]
fn premultiplied_alpha_is_divided_out() {
    let image = picture(ALPHA);
    assert_eq!(image.color(), ColorType::Rgba8);
    assert!(near(&image, (10, 20), [70, 120, 119, 255], 3));
    assert!(near(&image, (50, 20), [190, 122, 122, 128], 3));
    assert!(near(&image, (60, 44), [30, 40, 208, 128], 3));
}

#[test]
fn grey_and_ten_bit_pictures_are_read() {
    let grey = picture(GREY);
    assert!(
        near(&grey, (2, 2), [87, 87, 87, 255], 1) && near(&grey, (60, 44), [56, 56, 56, 255], 1)
    );
    let deep = picture(DEEP);
    assert_eq!(deep.color(), ColorType::Rgb16, "the extra bits are kept");
    assert_eq!(deep.dimensions(), (64, 48));
    // Still in Display P3, as libavif's 8-bit output is.
    assert!(near(&deep, (32, 24), [135, 132, 120, 255], 2));
    assert!(near(&deep, (6, 6), [235, 48, 28, 255], 2));
    // Worked out from the samples by the BT.709 matrix the file names.
    // libavif gives 208 for blue: its libyuv path cuts the blue weight to
    // fit in 8 bits.
    assert!(near(&deep, (60, 44), [27, 48, 218, 255], 1));
    let colours = decode(DEEP).expect("decodes").colours;
    assert_eq!(colours, Some(Colours::Cicp { primaries: 12, transfer: 13 }));
}

#[test]
fn broken_and_foreign_files_are_refused() {
    assert!(decode(&TURNED[..TURNED.len() / 2]).is_none(), "cut off");
    assert!(decode(b"not a picture").is_none() && decode(&[]).is_none());
    let heic = include_bytes!("../../sin-library/tests/fixtures/turned.heic");
    assert!(decode(heic).is_none(), "HEVC pictures are not AV1 ones");
    let mut junk = TURNED.to_vec();
    let middle = junk.len() - 200;
    junk[middle..].fill(0x55);
    assert!(decode(&junk).is_none_or(|avif| avif.picture.dimensions() == (48, 64)));
}

#[test]
fn the_files_properties_are_read_from_their_boxes() {
    let turned = Properties::of(TURNED);
    assert_eq!((turned.turns, turned.mirror), (3, None));
    let srgb = Cicp { primaries: 1, transfer: 13, matrix: 6, full: true };
    assert_eq!((turned.cicp, turned.colours()), (Some(srgb), None), "sRGB needs no turning");
    let flipped = Properties::of(FLIPPED);
    assert_eq!((flipped.turns, flipped.mirror), (1, Some(Axis::TopForBottom)));
    let deep = Properties::of(DEEP);
    assert_eq!(deep.cicp, Some(Cicp { primaries: 12, transfer: 13, matrix: 1, full: false }));
    assert_eq!(deep.colours(), Some(Colours::Cicp { primaries: 12, transfer: 13 }));
    assert_eq!(Properties::of(b"no boxes here"), Properties::default());
}

/// A box of `kind` holding `body`.
fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(8 + body.len()).expect("small");
    [&size.to_be_bytes()[..], &kind, body].concat()
}

/// A `meta` box whose primary item 300 has the properties `ipco` holds,
/// listed in a version 1 `ipma` with wide indices.
fn meta(ipco: &[u8], indices: &[u16]) -> Vec<u8> {
    let pitm = boxed(*b"pitm", &[&[1, 0, 0, 0][..], &300_u32.to_be_bytes()].concat());
    let mut ipma = vec![1, 0, 0, 1, 0, 0, 0, 2];
    ipma.extend_from_slice(&[0, 0, 0, 7, 1, 0, 1]);
    ipma.extend_from_slice(&300_u32.to_be_bytes());
    ipma.push(u8::try_from(indices.len()).expect("few"));
    ipma.extend(indices.iter().flat_map(|index| (index | 0x8000).to_be_bytes()));
    let iprp = boxed(*b"iprp", &[boxed(*b"ipco", ipco), boxed(*b"ipma", &ipma)].concat());
    boxed(*b"meta", &[&[0, 0, 0, 0][..], &pitm, &iprp].concat())
}

#[test]
fn profiles_mirrors_and_wide_indices_are_read() {
    let ipco = [
        boxed(*b"colr", b"profICC bytes"),
        boxed(*b"imir", &[1]),
        boxed(*b"irot", &[6]),
        boxed(*b"colr", b"nclx\x00\x09\x00\x10\x00\x09\x00"),
    ]
    .concat();
    let file = [boxed(*b"ftyp", b"avif"), meta(&ipco, &[1, 2, 3, 4, 9])].concat();
    let found = Properties::of(&file);
    assert_eq!(found.profile.as_deref(), Some(&b"ICC bytes"[..]));
    assert_eq!((found.turns, found.mirror), (2, Some(Axis::LeftForRight)));
    assert_eq!(found.cicp, Some(Cicp { primaries: 9, transfer: 16, matrix: 9, full: false }));
    assert_eq!(found.colours(), Some(Colours::Profile(b"ICC bytes".to_vec())), "a profile first");
    let unprofiled = Properties { profile: None, ..found };
    assert_eq!(unprofiled.colours(), Some(Colours::Cicp { primaries: 9, transfer: 16 }));
}

#[test]
fn boxes_are_walked_to_the_end_and_no_further() {
    let rest = boxed(*b"free", b"xy");
    let whole = [&[0, 0, 0, 0][..], b"mdat", b"to the end"].concat();
    assert_eq!(boxes(&whole).collect::<Vec<_>>(), [(*b"mdat", &b"to the end"[..])]);
    let large = [&1_u32.to_be_bytes()[..], b"wide", &19_u64.to_be_bytes(), b"abc", &rest].concat();
    assert_eq!(boxes(&large).map(|(kind, _)| kind).collect::<Vec<_>>(), [*b"wide", *b"free"]);
    let cut = [&100_u32.to_be_bytes()[..], b"long", b"short"].concat();
    assert_eq!(boxes(&cut).count(), 0);
    assert!(fits(&whole) && fits(&large) && fits(&[0; 7]) && !fits(&cut));
    assert_eq!(index_of(&[0x81], false), 1);
    assert_eq!(index_of(&[], true), 0);
}

/// A file of an `ftyp` box, a `meta` box holding `inside` and 64 bytes of
/// data.
fn holding(inside: &[u8]) -> Vec<u8> {
    let meta = boxed(*b"meta", &[&[0; 4][..], inside].concat());
    [boxed(*b"ftyp", b"avif"), meta, boxed(*b"mdat", &[0; 64])].concat()
}

/// An `iloc` box of version 0 whose pieces start and run four bytes wide,
/// placing `items` items, each one piece from the start to the end.
fn to_the_end(items: u16) -> Vec<u8> {
    let item = [0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    let all = item.repeat(usize::from(items));
    boxed(*b"iloc", &[&[0, 0, 0, 0, 0x44, 0][..], &items.to_be_bytes(), &all].concat())
}

#[test]
fn files_that_would_have_the_parser_ask_for_too_much_are_refused() {
    let refused = |file: &[u8]| !sound(file) && decode(file).is_none();
    let wide = [&1_u32.to_be_bytes()[..], b"ftyp", &u64::MAX.to_be_bytes(), b"avif"].concat();
    assert!(refused(&wide), "a box claims more than the file holds");
    let long = [&100_u32.to_be_bytes()[..], b"iloc", &[0; 8]].concat();
    assert!(refused(&holding(&long)), "a box claims more than its parent holds");
    let auxc = boxed(*b"ipco", &[&100_u32.to_be_bytes()[..], b"auxC"].concat());
    assert!(refused(&holding(&boxed(*b"iprp", &auxc))), "a property claims too much");
    assert!(refused(&holding(&boxed(*b"iinf", &[1, 0, 0, 0, 255, 255, 255, 255]))));
    assert!(refused(&holding(&boxed(*b"iloc", &[2, 0, 0, 0, 0, 0, 255, 255, 255, 255]))));
    let empty = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0, 1, 0, 0, 255, 255]].concat();
    assert!(refused(&holding(&boxed(*b"iloc", &empty))), "pieces of no bytes at all");
    assert!(sound(&holding(&to_the_end(4))) && refused(&holding(&to_the_end(5))));
    assert!([TURNED, FLIPPED, ALPHA, GREY, DEEP].into_iter().all(sound));
}
