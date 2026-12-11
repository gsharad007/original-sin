use sin_catalog::Meta;

use super::*;
use crate::export::Format;
use crate::writeback::rewrite as write;
use crate::writeback::tests::{picture, pixels, said, starred};

fn kinds(bytes: &[u8]) -> Vec<[u8; 4]> {
    chunks(bytes).expect("chunks").0.iter().map(|chunk| chunk.kind).collect()
}

#[test]
fn a_simple_webp_gains_a_header_and_its_packet_and_keeps_its_picture() {
    let webp = picture(Format::WebP);
    assert_eq!(kinds(&webp), [*b"VP8L"]);
    let written = write(&webp, &starred()).expect("written").expect("changed");
    assert_eq!(kinds(&written), [*b"VP8X", *b"VP8L", *b"XMP "]);
    let (found, _) = chunks(&written).expect("chunks");
    let header = found[0].data(&written);
    assert_eq!(header, [XMP_FLAG, 0, 0, 0, 15, 0, 0, 11, 0, 0], "16 by 12, no see-through");
    assert_eq!(pixels(&written), pixels(&webp));
    assert_eq!(said(&written).caption.as_deref(), Some("Low tide"));
    assert_eq!(write(&written, &starred()), Ok(None), "nothing new to say");
    let again = write(&written, &Meta { caption: Some("High".into()), ..starred() });
    let again = again.expect("written").expect("changed");
    assert_eq!(kinds(&again), [*b"VP8X", *b"VP8L", *b"XMP "], "one packet, where it was");
    assert_eq!(said(&again).caption.as_deref(), Some("High"));
}

#[test]
fn see_through_pictures_say_so_and_other_chunks_stay_after_the_packet() {
    let pixels = image::RgbaImage::from_fn(5, 3, |x, _| {
        image::Rgba([9, 9, 9, if x == 0 { 0 } else { 255 }])
    });
    let webp = crate::export::encode(&image::DynamicImage::ImageRgba8(pixels), Format::WebP);
    let mut odd = webp.expect("encoded");
    odd.extend_from_slice(b"UNKN\x03\0\0\0abc\0");
    let size = u32::try_from(odd.len() - 8).expect("size");
    odd[4..8].copy_from_slice(&size.to_le_bytes());
    let written = write(&odd, &starred()).expect("written").expect("changed");
    assert_eq!(kinds(&written), [*b"VP8X", *b"VP8L", *b"XMP ", *b"UNKN"]);
    let (found, _) = chunks(&written).expect("chunks");
    assert_eq!(found[0].data(&written)[0], XMP_FLAG | ALPHA_FLAG);
    assert_eq!(found[3].whole(&written), b"UNKN\x03\0\0\0abc\0");
    assert!(image::load_from_memory(&written).is_ok());
}

#[test]
fn lossy_pictures_give_their_size_and_broken_files_are_refused() {
    let mut vp8 = vec![0x10, 0x02, 0x00, 0x9D, 0x01, 0x2A];
    vp8.extend_from_slice(&(0x0280_u16 | 0x4000).to_le_bytes());
    vp8.extend_from_slice(&480_u16.to_le_bytes());
    assert_eq!(canvas(*b"VP8 ", &vp8), Some((640, 480, false)), "the scale bits left off");
    assert_eq!(canvas(*b"VP8 ", &vp8[..5]), None);
    assert_eq!(canvas(*b"ALPH", &vp8), None);
    let webp = picture(Format::WebP);
    let cut = &webp[..webp.len() - 3];
    assert!(write(cut, &starred()).is_err(), "shorter than it says");
    let mut lying = webp.clone();
    lying[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(write(&lying, &starred()).is_err(), "a chunk longer than the file");
}
