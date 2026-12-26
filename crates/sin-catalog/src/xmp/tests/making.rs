//! How a file was made, written and read back, and kept apart from what a
//! packet says of the file itself.

use std::path::Path;

use sin_core::ContentHash;

use super::*;
use crate::develop::tests::everything;
use crate::{Making, Original};

/// A collage of an edited photo and one whose face has words of its own.
fn collage() -> Making {
    let content = |byte| ContentHash::from_bytes([byte; 32]);
    let edited = (Rotation::quarter_turns(3), everything());
    let first = Original::new(Path::new("trip/A & \"B\" <1>.jpg"), content(1), edited);
    let second = Original::whole(Path::new("b.heic"), content(2)).with("Face", &"0.5 0.25 0.1 1");
    Making::new("collage", vec![first, second]).with("Style", &"Pile").with("Angle", &0.1_f64)
}

#[test]
fn how_a_file_was_made_reads_back_whole() {
    let written = telling(None, &collage());
    assert_eq!(making(&written), Some(collage()), "{written}");
    assert!(written.contains(&format!("sin:App=\"Original Sin {}", env!("CARGO_PKG_VERSION"))));
    assert!(!written.contains("trip"), "folders are nobody else's business");
    assert_eq!(making(&write(None, &rich())), None);
    let none = Making::new("copy", Vec::new()).with("Watermark", &"two\nlines");
    let back = making(&telling(None, &none)).expect("read");
    assert_eq!(back.settings, [("Watermark".to_owned(), "two lines".to_owned())]);
}

#[test]
fn the_record_never_passes_for_edits_still_to_be_made() {
    let entry = photo("a.jpg", rich());
    let packet = for_copy(&entry, true).expect("a packet");
    let told = telling(Some(&packet), &collage());
    assert_eq!(read(&told), read(&packet));
    assert_eq!(read(&told).develop, crate::develop::Develop::default());
    assert_eq!(read(&telling(None, &collage())), Meta::default());
}

#[test]
fn a_new_record_takes_the_place_of_the_old_and_later_changes_keep_it() {
    let other = Making::new("copy", Vec::new());
    let told = telling(Some(&telling(Some(&write(None, &rich())), &collage())), &other);
    assert_eq!((making(&told), told.matches("sin:MadeFrom").count()), (Some(other.clone()), 2));
    let starred = Meta { rating: Rating::new(5).expect("stars"), ..read(&told) };
    let changed = write(Some(&told), &starred);
    assert_eq!((making(&changed), read(&changed)), (Some(other), starred));
}

#[test]
fn what_a_packet_said_before_comes_back_without_the_record() {
    let before = for_copy(&photo("a.jpg", rich()), true).expect("a packet");
    let told = telling(Some(&before), &collage());
    let found = told_in(told.as_bytes()).expect("a packet");
    let back = untold(&found).expect("more than the record");
    assert_eq!(telling(Some(&back), &collage()), told, "to the byte");
    assert_eq!((making(&back), read(&back)), (None, read(&before)));
    assert_eq!(untold(&telling(None, &collage())), None);
    assert_eq!(told_in(before.as_bytes()), None);
}

#[test]
fn settings_read_back_as_what_they_were_written_from() {
    let back = making(&telling(None, &collage())).expect("read");
    assert_eq!((back.text("Style"), back.value("Angle")), (Some("Pile"), Some(0.1_f64)));
    assert_eq!((back.value::<u32>("Style"), back.value::<u32>("Shape")), (None, None));
    let faces: Vec<_> = back.originals.iter().map(|one| one.text("Face")).collect();
    assert_eq!(faces, [None, Some("0.5 0.25 0.1 1")]);
    let older = Making { app: "Original Sin 0.0.0".into(), ..back.clone() };
    assert_eq!((back.is_this_version(), older.is_this_version()), (true, false));
}

/// The collage as it reads once this in its record has become that.
fn changed(from: &str, to: &str) -> Making {
    let written = telling(None, &collage());
    assert_eq!(written.matches(from).count(), 1, "{from} in {written}");
    making(&written.replace(from, to)).expect("read")
}

#[test]
fn a_record_that_cannot_be_read_in_part_says_so() {
    let hash = "02".repeat(32);
    let harmed = [
        (format!("sin:Content=\"{hash}\""), "sin:Content=\"02\"".to_owned()),
        (format!("sin:Content=\"{hash}\""), format!("sin:Contents=\"{hash}\"")),
        ("sin:Rotation=\"270\"".into(), "sin:Rotation=\"27x\"".into()),
        ("sin:Rotation=\"270\"".into(), "sin:Rotation=\"45\"".into()),
        ("sin:Crop=\"".into(), "sin:Crop=\"x".into()),
        ("sin:Clarity=\"".into(), "sin:Clarity=\"x".into()),
    ];
    for (from, to) in harmed {
        assert!(changed(&from, &to).damaged, "{from} as {to}");
    }
}

#[test]
fn names_past_the_first_few_are_counted() {
    let named = |names: &[&str]| {
        let whole =
            |name: &&str| Original::whole(Path::new(name), ContentHash::from_bytes([0; 32]));
        Making::new("collage", names.iter().map(whole).collect()).summary()
    };
    assert_eq!(named(&["a", "b", "c"]), "a, b, c");
    assert_eq!(named(&["a", "b", "c", "d", "e"]), "a, b, c and 2 more");
}

#[test]
fn a_packet_that_goes_on_elsewhere_says_so_once_beside_all_else() {
    let before = write(None, &rich());
    let first = continued(Some(&before), "0123AB");
    let again = continued(Some(&first), "CDEF45");
    assert!(first.contains("xmpNote:HasExtendedXMP=\"0123AB\""), "{first}");
    assert!(again.contains("HasExtendedXMP=\"CDEF45\"") && !again.contains("0123AB"), "{again}");
    assert_eq!((read(&again), making(&again)), (read(&before), None));
}

/// The parts of a long packet, each a segment, with this many bytes in the
/// whole.
fn parts(texts: &[(u32, &str)], length: u32) -> Vec<u8> {
    let segment = |&(offset, text): &(u32, &str)| {
        let numbers = [length.to_be_bytes(), offset.to_be_bytes()].concat();
        let body = [PART, &[b'A'; 32], &numbers, text.as_bytes()].concat();
        let size = u16::try_from(body.len() + 2).expect("short").to_be_bytes();
        [&[0xFF, 0xE1][..], &size, &body].concat()
    };
    let parts: Vec<Vec<u8>> = texts.iter().map(segment).collect();
    [&[0xFF, 0xD8][..], &parts.concat(), &[0xFF, 0xD9]].concat()
}

#[test]
fn a_long_packet_is_read_only_when_all_of_it_is_there() {
    let whole = telling(None, &collage());
    let whole = whole.lines().filter(|line| !line.contains("xpacket")).collect::<String>();
    let length = u32::try_from(whole.len()).expect("short");
    let (first, second) = whole.split_at(200);
    let swapped = parts(&[(200, second), (0, first)], length);
    assert_eq!(making_in(&swapped), Some(collage()));
    assert_eq!(making_in(&parts(&[(0, first)], length)), None);
    assert_eq!(making_in(&parts(&[], length)), None);
    let (first, second) = (parts(&[(0, first)], length), parts(&[(200, second)], length));
    let first = first.strip_suffix(&[0xFF, 0xD9]).expect("an end");
    let joined = |between: &[u8]| [first, between, &second[2..]].concat();
    assert_eq!(making_in(&joined(&[])), Some(collage()));
    assert_eq!(making_in(&joined(&[0xFF, 0xDA, 0, 2])), None, "the picture has begun");
    assert_eq!(making_in(&joined(&[0, 0xE1, 0, 2])), None, "no more segments");
    assert_eq!(making_in(b"\xFF\xD8\xFF\xE1\0"), None);
}

#[test]
fn only_what_a_packet_says_of_the_photo_is_rewritten() {
    let other = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Bag xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="2"/></rdf:RDF></x:xmpmeta>"#;
    let written = write(Some(other), &rich());
    assert!(written.contains("xmp:Rating=\"2\""), "{written}");
    assert_eq!(read(&written), read(&write(None, &rich())));
}
