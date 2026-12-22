use super::*;
use crate::writeback::rewrite as write;
use crate::writeback::tests::{grown, said, starred};

const TURNED: &[u8] = include_bytes!("../../../../sin-imaging/tests/fixtures/turned.heic");
const DEEP: &[u8] = include_bytes!("../../../../sin-imaging/tests/fixtures/deep.heic");
const ALPHA: &[u8] = include_bytes!("../../../../sin-avif/tests/fixtures/alpha.avif");

fn heic_pixels(bytes: &[u8]) -> Vec<u8> {
    sin_imaging::heif::decode(bytes)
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

/// The photo with a packet said to describe the picture `item` in place of
/// its primary one, as an iPhone's gain map has.
fn describing_another(heic: &[u8], item: u16) -> Vec<u8> {
    let said =
        sin_catalog::Meta { place: sin_core::Place::try_new(1.0, 2.0, None), ..Default::default() };
    let mut bytes = write(heic, &said).expect("written").expect("changed");
    let iref = File::read(&bytes).and_then(|f| f.child(*b"iref")).expect("references");
    bytes[iref.end - 2..iref.end].copy_from_slice(&item.to_be_bytes());
    bytes
}

#[test]
fn the_packet_of_another_picture_in_the_file_is_left_alone() {
    let heic = describing_another(TURNED, 77);
    let theirs = |bytes: &[u8]| {
        let file = File::read(bytes).expect("read");
        let id = file.infos.iter().find(|info| info.xmp).expect("a packet").id;
        let place = file.iloc.items.iter().find(|l| l.item == id).expect("placed");
        file.data(bytes, place).expect("in the file")
    };
    assert!(File::read(&heic).expect("read").xmp().is_none(), "none of the photo's own");
    let written = write(&heic, &starred()).expect("written").expect("changed");
    assert_eq!(theirs(&written), theirs(&heic));
    assert_eq!(heic_pixels(&written), heic_pixels(TURNED));
    let (_, text) = own_packet(&written, &File::read(&written).expect("read")).expect("ours");
    assert_eq!(sin_catalog::xmp::read(&text).caption.as_deref(), Some("Low tide"));
    assert_eq!(write(&written, &starred()), Ok(None), "nothing new to say");
    assert_eq!(sin_engine::said_in(&heic), None, "theirs says nothing of the photo");
    let read_back = sin_engine::said_in(&written).expect("ours, though it comes second");
    assert_eq!(read_back.caption.as_deref(), Some("Low tide"));
}

#[test]
fn a_longer_packet_fits_in_the_room_left_then_moves_to_the_end() {
    assert_eq!(heic_pixels(&grown(TURNED)), heic_pixels(TURNED));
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
