use super::*;

/// The markers of a file's segments, and what those hold.
type Segments = Vec<(u8, Vec<u8>)>;

/// The segments of a file of 20 by 10 pixels in three colours, named so.
fn named(names: [u8; 3]) -> Segments {
    let codes = [&[0x00, 1][..], &[0; 15], &[0, 0x10, 1], &[0; 15], &[0]].concat();
    let mut frame = vec![8, 0, 10, 0, 20, 3];
    frame.extend(names.iter().flat_map(|&name| [name, 0x11, 0]));
    let mut scan = vec![3];
    scan.extend(names.iter().flat_map(|&name| [name, 0]));
    scan.extend([0, 63, 0]);
    vec![(0xDB, [vec![0], vec![1; 64]].concat()), (0xC4, codes), (0xC0, frame), (0xDA, scan)]
}

fn file(segments: &Segments) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    for (marker, body) in segments {
        bytes.extend([0xFF, *marker]);
        bytes.extend(u16::try_from(body.len() + 2).expect("short").to_be_bytes());
        bytes.extend(body);
    }
    bytes
}

/// How the colours of such a file are kept, with segments put before all
/// others.
fn colours(names: [u8; 3], said: &[(u8, &[u8])]) -> Option<Colours> {
    let said = said.iter().map(|&(marker, body)| (marker, body.to_vec()));
    let segments = said.chain(named(names)).collect();
    read(&file(&segments)).map(|header| header.colours)
}

#[test]
fn the_size_and_the_colours_are_read() {
    let bytes = file(&named([1, 2, 3]));
    let header = read(&bytes).expect("a header");
    assert_eq!((header.size, header.parts.len()), ((20, 10), 3));
    assert_eq!((header.colours, header.restart), (Colours::Ycc, 0));
}

#[test]
fn colours_are_told_by_their_names_then_by_who_wrote_the_file() {
    const JFIF: (u8, &[u8]) = (0xE0, b"JFIF\0");
    const PLAIN: (u8, &[u8]) = (0xEE, b"Adobe\0d\0\0\0\0\0");
    assert_eq!(colours(*b"RGB", &[JFIF]), Some(Colours::Rgb));
    assert_eq!(colours([1, 34, 35], &[JFIF]), None);
    let other = |said: &[(u8, &[u8])]| colours([7, 8, 9], said);
    assert_eq!(other(&[]), Some(Colours::Ycc));
    assert_eq!(other(&[PLAIN]), Some(Colours::Rgb));
    assert_eq!(other(&[JFIF, PLAIN, (0xE0, b"JFXX\0")]), Some(Colours::Ycc));
    assert_eq!(other(&[(0xEE, b"Adobe\0d\0\0\0\0\x01")]), Some(Colours::Ycc));
    assert_eq!(other(&[(0xEE, b"Adobe\0d\0\0\0\0\x02")]), None);
    assert_eq!(other(&[(0xEE, b"Others\0\0\0\0\0\0")]), Some(Colours::Ycc));
    assert_eq!(other(&[(0xF0, b"")]), None, "kept for other kinds of JPEG");
}

#[test]
fn a_file_put_together_otherwise_is_refused() {
    let refused = |change: fn(&mut Segments)| {
        let mut segments = named([1, 2, 3]);
        change(&mut segments);
        read(&file(&segments)).is_none()
    };
    assert!(!refused(|_| ()));
    assert!(refused(|all| all.insert(3, all[2].clone())), "two frames");
    assert!(refused(|all| all.insert(3, (0xFE, vec![]))), "a comment after the frame");
    assert!(!refused(|all| all.insert(2, (0xFE, vec![]))), "and one before it");
    assert!(refused(|all| all[2].1[2] = 0), "no height");
    assert!(refused(|all| all[2].1[4] = 0), "no width");
    assert!(refused(|all| all[2].1[7] = 0x31), "three blocks across");
    assert!(refused(|all| all[2].1[7] = 0x13), "three blocks down");
    assert!(!refused(|all| all[2].1[7] = 0x22));
    assert!(refused(|all| all[3].1[1] = 2), "colours in another order");
}

#[test]
fn how_coarse_frequencies_are_is_kept_in_one_byte_or_two() {
    let bytes: Vec<u8> = (0..=130).collect();
    let (steps, rest) = coarseness(0, &bytes).expect("in one byte");
    assert_eq!((steps[0], steps[63], rest.len()), (0, 63, 67));
    let (steps, rest) = coarseness(1, &bytes).expect("in two");
    assert_eq!((steps[0], steps[63], rest.len()), (1, 126 * 256 + 127, 3));
    assert!(coarseness(2, &bytes).is_none() && coarseness(1, &bytes[..127]).is_none());
}
