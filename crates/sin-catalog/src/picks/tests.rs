use sin_core::{ContentHash, Facts, MediaKind};

use super::*;
use crate::albums::Albums;
use crate::entry::Entry;
use crate::meta::Meta;

fn catalog() -> Catalog {
    let photo = |at: u8| {
        let content = ContentHash::from_bytes([at; 32]);
        let facts = Facts::bare(format!("{at}.jpg").into(), MediaKind::Photo, content);
        Entry::new(facts, Meta::default())
    };
    let photos: Vec<Entry> = (1..=3).map(photo).collect();
    let copy = photos[0].copied(2, Meta::default());
    Catalog::new(photos.into_iter().chain([copy]).collect(), Albums::default())
}

fn found(text: &str) -> (Vec<String>, Vec<(String, String)>, usize) {
    let catalog = catalog();
    let picked = read(text).among(&catalog);
    let mark = |at: usize| Mark::of(&catalog.entries()[at]).to_string();
    let remarks = picked.remarks.into_iter().map(|(at, remark)| (mark(at), remark));
    (picked.photos.into_iter().map(mark).collect(), remarks.collect(), picked.lost)
}

#[test]
fn a_mark_is_read_as_it_is_written() {
    for entry in catalog().entries() {
        let mark = Mark::of(entry);
        assert_eq!(Mark::parse(&mark.to_string()), Some(mark));
        let placed = Mark::placed(entry);
        assert_eq!(Mark::parse(&placed.to_string()), Some(placed));
    }
    for odd in [
        "",
        "0101",
        "0101010101-0-x",
        "010101010g",
        "0101010101-x",
        "01010101010",
        "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
    ] {
        assert_eq!(Mark::parse(odd), None, "{odd}");
    }
}

#[test]
fn picks_and_remarks_find_their_photos() {
    let text = "Picks from Rome: day 1\n0001 0101010101 picked\n0002 0202020202 picked: Crop: left\n\
                0003 0101010101-2 remark: Not this\n0009 9999999999 picked\nEnd of picks";
    assert_eq!(read(text).title.as_deref(), Some("Rome: day 1"));
    let remarks = vec![
        ("0202020202".to_owned(), "Crop: left".to_owned()),
        ("0101010101-2".to_owned(), "Not this".to_owned()),
    ];
    let (photos, mut said, lost) = found(text);
    said.sort_by_key(|(mark, _)| std::cmp::Reverse(mark.clone()));
    assert_eq!((photos, said, lost), (vec!["0101010101".into(), "0202020202".into()], remarks, 1));
}

#[test]
fn a_mailed_answer_is_read_through_its_quoting_and_broken_lines() {
    let text = "Hi!\n\n> Picks from Rome\r\n> 0001 0101010101 picked: Please make this\r\n> one \
                brighter\r\n>\r\n> 0002 0202020202 picked\r\n> not a remark\r\n> End of picks\r\nBye";
    let remark = "Please make this one brighter".to_owned();
    let picked = ["0101010101", "0202020202"].map(str::to_owned).to_vec();
    assert_eq!(found(text), (picked, vec![("0101010101".into(), remark)], 0));
}

#[test]
fn two_peoples_picks_come_together() {
    let text = "0001 0303030303 remark: Lovely\n0001 0303030303 picked: Yes!";
    let remarks = vec![("0303030303".to_owned(), "Lovely \u{b7} Yes!".to_owned())];
    assert_eq!(found(text), (vec!["0303030303".into()], remarks, 0));
}

#[test]
fn other_text_holds_no_picks() {
    for text in ["", "Picks from Rome", "0101010101", "0001 0101010101 perhaps", "a picked b"] {
        assert!(read(text).is_empty(), "{text}");
    }
}

/// Two files that hold the same, and a photo of its own.
fn twins() -> Catalog {
    let photo = |(path, content): (&str, u8)| {
        let content = ContentHash::from_bytes([content; 32]);
        Entry::new(Facts::bare(path.into(), MediaKind::Photo, content), Meta::default())
    };
    let photos = [("a.jpg", 1), ("b/a.jpg", 1), ("c.jpg", 2)].map(photo);
    Catalog::new(photos.into(), Albums::default())
}

#[test]
fn files_that_hold_the_same_are_told_apart() {
    let catalog = twins();
    let marks = catalog.marks(&[0, 1, 2]);
    let shown: Vec<String> = marks.iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["0101010101-0-64f3f8c1", "0101010101-0-9d6c29d4", "0202020202"]);
    let text = format!("0002 {} picked: Bigger\n0001 {} remark: No", shown[1], shown[0]);
    let picked = read(&text).among(&catalog);
    let remarks = vec![(0, "No".to_owned()), (1, "Bigger".to_owned())];
    assert_eq!(picked, Picked { photos: vec![1], remarks, lost: 0 });
}

#[test]
fn a_photo_that_moved_since_or_was_marked_without_a_place_is_still_found() {
    for mark in ["0101010101-0-00000001", "0101010101"] {
        let picked = read(&format!("0001 {mark} picked")).among(&twins());
        assert_eq!((picked.photos, picked.lost), (vec![0], 0), "{mark}");
    }
}
