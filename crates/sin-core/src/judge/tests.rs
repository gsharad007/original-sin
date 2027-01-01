use std::path::PathBuf;

use super::*;
use crate::facts::{Google, MediaKind};

fn file(path: &str, label: u8) -> Facts {
    let kind = if path.ends_with("mp4") { MediaKind::Video } else { MediaKind::Photo };
    Facts::bare(path.into(), kind, ContentHash::from_bytes([label; 32]))
}

fn told(taken: i64, file: Facts) -> Facts {
    let taken = Some(UtcSecond::from_unix(taken));
    Facts { google: Some(Box::new(Google { taken, ..Google::default() })), ..file }
}

/// The file of these copies that stands for the others.
fn stands(copies: &[Facts]) -> PathBuf {
    let judged = judge(&[], copies);
    let of = judged.into_iter().find_map(|judgement| match judgement.verdict {
        Verdict::Redundant { of } => Some(of),
        _ => None,
    });
    of.expect("a copy")
}

#[test]
fn the_copy_that_something_dates_stands_for_the_others() {
    let (year, album) = ("Photos from 2019/a.jpg", "Trip/a.jpg");
    assert_eq!(stands(&[file(album, 1), file(year, 1)]), Path::new(year));
    assert_eq!(stands(&[told(9, file(album, 1)), file(year, 1)]), Path::new(album));
    assert_eq!(stands(&[told(9, file(album, 1)), told(9, file(year, 1))]), Path::new(year));
    let named = Facts { named: Some(UtcSecond::from_unix(9)), ..file(album, 1) };
    assert_eq!(stands(&[named, file(year, 1)]), Path::new(album));
}

#[test]
fn the_folder_of_a_year_is_known_in_other_languages() {
    let copies = [file("A/a.jpg", 1), file("Fotos von 2019/a.jpg", 1)];
    assert_eq!(stands(&copies), Path::new("Fotos von 2019/a.jpg"));
}

#[test]
fn a_recording_is_known_by_its_own_time_and_by_googles() {
    let own = |second| Facts { utc: Some(UtcSecond::from_unix(second)), ..file("v.mp4", 1) };
    let sent = |google, second| told(google, Facts { utc: own(second).utc, ..file("w.mp4", 2) });
    let verdict = |held: Facts, sent: Facts| judge(&[held], &[sent]).remove(0).verdict;
    let doubted = Verdict::Review { doubt: Doubt::Recording, candidates: vec!["v.mp4".into()] };
    assert_eq!(verdict(own(5), sent(8, 5)), doubted, "Google was told another time");
    assert_eq!(verdict(own(8), sent(8, 5)), doubted);
    assert_eq!(verdict(told(8, own(5)), sent(8, 5)), doubted, "once, by both");
    assert_eq!(verdict(own(6), sent(8, 5)), Verdict::Import);
    assert_eq!(verdict(file("v.mp4", 1), file("w.mp4", 2)), Verdict::Import);
}
