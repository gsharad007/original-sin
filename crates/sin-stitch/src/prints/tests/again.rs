//! Prints cut out of their scan again from what they say of themselves.

use super::*;

fn read(root: &Path, facts: &Facts) -> Vec<u8> {
    std::fs::read(root.join(&facts.path)).expect("read")
}

/// Saves the scan in the folder.
pub(super) fn saved_scan(root: &Path, scan: Deep) -> Source {
    image::DynamicImage::ImageRgb16(scan).save(root.join("scan.png")).expect("saved");
    let origin = Origin { relative: "scan.png".into(), ..Origin::default() };
    let content = sin_engine::hash_of(b"the scan");
    Source { content, rotation: Rotation::default(), origin }
}

/// Checks that the print made again from what it says alone is the same to
/// the byte, and is saved beside the first.
pub(super) fn makes_the_same(root: &Path, source: &Source, facts: &Facts) {
    let said = sin_catalog::xmp::making_in(&read(root, facts)).expect("how it was made");
    let (number, print) = Print::from_making(&said).expect("which print");
    let made = again(root, source, (number, &print)).expect("made again");
    assert_ne!(made.path, facts.path);
    assert_eq!(read(root, &made), read(root, facts));
}

#[test]
fn a_print_that_cannot_have_lain_on_the_scan_is_refused() {
    let root = tempfile::tempdir().expect("root");
    let source = saved_scan(root.path(), scan((60, 40), &[]));
    let print = Print { centre: (30.0, 20.0), size: (4e9, 10.0), angle: 0.0 };
    let why = again(root.path(), &source, (1, &print)).map(|made| made.path);
    let told = "The print is larger than scan.png, which it is said to lie on.";
    assert_eq!(why, Err(told.to_owned()));
    let endless = Print { angle: f64::INFINITY, ..print };
    assert_eq!(Print::from_making(&making(&source, 1, &print)), Some((1, print)));
    assert_eq!(Print::from_making(&making(&source, 1, &endless)), None);
    assert_eq!(Print::from_making(&Making::new("panorama", Vec::new())), None);
}

#[test]
fn a_print_may_be_as_long_as_its_scan_is_from_corner_to_corner() {
    let scan = scan((40, 30), &[]);
    let fits =
        |across, down| Print { centre: (20.0, 15.0), size: (across, down), angle: 0.0 }.fits(&scan);
    assert!(fits(51.0, 1.0) && fits(1.0, 51.0));
    assert!(!fits(51.5, 1.0) && !fits(1.0, 51.5) && !fits(0.5, 9.0));
}
