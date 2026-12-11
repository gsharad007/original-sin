use sin_catalog::Meta;

use super::*;
use crate::writeback::rewrite as write;
use crate::writeback::tests::{said, starred};

const TURNED: &[u8] = include_bytes!("../../../tests/fixtures/turned.heic");
const DEEP: &[u8] = include_bytes!("../../../tests/fixtures/deep.heic");
const ALPHA: &[u8] = include_bytes!("../../../../sin-avif/tests/fixtures/alpha.avif");

fn heic_pixels(bytes: &[u8]) -> Vec<u8> {
    crate::heif::decode(bytes)
        .expect("a picture")
        .to_rgba16()
        .into_raw()
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect()
}

fn avif_pixels(bytes: &[u8]) -> Vec<u8> {
    sin_avif::decode(bytes)
        .expect("a picture")
        .picture
        .to_rgba16()
        .into_raw()
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect()
}

fn captioned(words: usize) -> Meta {
    Meta { caption: Some(vec!["tide"; words].join(" ")), ..starred() }
}

fn packets(bytes: &[u8]) -> usize {
    bytes.windows(10).filter(|window| window == b"<x:xmpmeta").count()
}

#[test]
fn a_heic_photo_gains_an_item_for_its_packet_and_keeps_its_picture() {
    for heic in [TURNED, DEEP] {
        let written = write(heic, &starred()).expect("written").expect("changed");
        assert_eq!(heic_pixels(&written), heic_pixels(heic));
        assert_eq!(said(&written).caption.as_deref(), Some("Low tide"));
        let file = File::read(&written).expect("read");
        assert!(file.xmp().is_some() && file.child(*b"iref").is_some());
        assert_eq!(write(&written, &starred()), Ok(None), "nothing new to say");
    }
}

#[test]
fn a_longer_packet_fits_in_the_room_left_then_moves_to_the_end() {
    let heic = write(TURNED, &starred()).expect("written").expect("changed");
    let longer = write(&heic, &captioned(100)).expect("written").expect("changed");
    assert_eq!(longer.len(), heic.len(), "written where it was");
    let longest = write(&longer, &captioned(1000)).expect("written").expect("changed");
    assert!(longest.len() > longer.len());
    assert_eq!(said(&longest).caption.map(|c| c.len()), Some(4999));
    assert_eq!(packets(&longest), 1, "the old one blanked");
    assert_eq!(heic_pixels(&longest), heic_pixels(TURNED));
}

#[test]
fn an_avif_photo_with_see_through_parts_keeps_them() {
    let written = write(ALPHA, &starred()).expect("written").expect("changed");
    assert_eq!(avif_pixels(&written), avif_pixels(ALPHA));
    assert_eq!(said(&written).rating, starred().rating);
    let file = File::read(&written).expect("read");
    let references = file.child(*b"iref").expect("references");
    let old = File::read(ALPHA).and_then(|f| f.child(*b"iref")).expect("references");
    assert!(written[references.body..references.end].starts_with(&ALPHA[old.body..old.end]));
}

#[test]
fn files_laid_out_otherwise_are_refused() {
    let mut moov = TURNED.to_vec();
    moov.extend_from_slice(b"\0\0\0\x08moov");
    assert_eq!(write(&moov, &starred()), Err(LAYOUT.to_owned()), "an image sequence");
    let mut endless = TURNED.to_vec();
    endless.extend_from_slice(b"\0\0\0\0free");
    assert_eq!(write(&endless, &starred()), Err(UNREADABLE.to_owned()));
    assert!(write(&TURNED[..300], &starred()).is_err(), "cut short");
}
