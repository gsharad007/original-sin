use image::{GrayImage, Luma};

use super::*;
use sin_cast::SaturatingFrom;

/// A light line with dark blocks standing for letters, at these columns.
fn line(width: u32, blocks: &[(u32, u32)]) -> GrayImage {
    GrayImage::from_fn(width, 30, |x, y| {
        let inked = (8..22).contains(&y) && blocks.iter().any(|(l, r)| (*l..*r).contains(&x));
        Luma([if inked { 20 } else { 230 }])
    })
}

#[test]
fn a_line_is_split_at_gaps_as_wide_as_a_quarter_of_its_text() {
    let narrow = line(120, &[(5, 15), (17, 27), (29, 39)]);
    assert_eq!(words(&narrow).len(), 1, "gaps between letters do not split");
    let two = line(120, &[(5, 15), (17, 27), (60, 70), (72, 82)]);
    let found = words(&two);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!((found[0].left, found[0].right), (5, 27));
    assert_eq!((found[1].left, found[1].right), (60, 82));
    assert!(found[0].top < 8 && found[0].bottom > 22, "a margin around the text");
}

#[test]
fn light_ink_on_dark_is_read_as_well_as_dark_on_light() {
    let light_on_dark = GrayImage::from_fn(120, 30, |x, y| {
        let inked = (8..22).contains(&y) && ((5..27).contains(&x) || (60..82).contains(&x));
        Luma([if inked { 240 } else { 15 }])
    });
    assert_eq!(words(&light_on_dark).len(), 2);
}

#[test]
fn blank_lines_and_rules_hold_no_words() {
    assert_eq!(words(&GrayImage::from_pixel(50, 20, Luma([128]))), []);
    let ruled = GrayImage::from_fn(60, 20, |_, y| Luma([if y == 10 { 0 } else { 255 }]));
    assert!(words(&ruled).is_empty(), "a rule across the line is not text");
}

#[test]
fn a_word_is_stretched_to_what_the_reader_looks_at() {
    let word = line(40, &[(4, 36)]);
    let levels = planes(&word).expect("planes");
    assert_eq!(levels.len(), usize::saturating_from(WIDTH * HEIGHT));
    assert!((levels[0] - scaled_level(230)).abs() < 1e-5, "the paper in the corner");
    assert!(levels.iter().all(|level| (-1.0..=1.0).contains(level)));
    assert!(planes(&GrayImage::new(0, 4)).is_none());
}

/// Scores for steps, each step sure of one class.
fn scores(steps: &[usize], sure: f32) -> Vec<f32> {
    let classes = LETTERS.len() + 1;
    let mut scores = vec![0.0; steps.len() * classes];
    for (step, class) in steps.iter().enumerate() {
        scores[step * classes + class] = sure;
    }
    scores
}

#[test]
fn the_readers_scores_are_read_dropping_blanks_and_repeats() {
    let classes = LETTERS.len() + 1;
    let (c, a, t, one) = (13, 11, 30, 2);
    let word = scores(&[0, c, c, 0, a, 0, t, t, 0, one, one], 20.0);
    assert_eq!(decode(&word, classes).as_deref(), Some("cat1"));
    let double = scores(&[a, 0, a], 20.0);
    assert_eq!(decode(&double, classes).as_deref(), Some("aa"), "a blank between keeps both");
    assert_eq!(decode(&scores(&[c, 0, 0], 20.0), classes), None, "one letter is no word");
    assert_eq!(decode(&scores(&[c, a, t], 1.0), classes), None, "unsure");
    let unknown =
        vec![0.0; 100].into_iter().enumerate().map(|(i, _)| if i == 99 { 20.0 } else { 0.0 });
    assert_eq!(decode(&unknown.collect::<Vec<_>>(), 100), None, "not one of the letters");
}

#[test]
fn otsu_splits_two_levels_between_them() {
    let picture = GrayImage::from_fn(10, 10, |x, _| Luma([if x < 3 { 40 } else { 200 }]));
    let threshold = otsu(&picture);
    assert!((40..200).contains(&threshold), "{threshold}");
}
