use super::*;
use crate::facts::MediaKind;
use crate::hash::VisualHash;
use crate::judge::judge;

fn hash(label: u8) -> ContentHash {
    ContentHash::from_bytes([label; 32])
}

/// A photo of one moment and look, this wide.
fn photo(path: &str, label: u8, width: u32) -> Facts {
    Facts {
        bytes: 1000,
        local: LocalSecond::parse_exif("2024:03:15 10:20:30"),
        shape: Dimensions::try_new(width, width / 2),
        visual: Some(VisualHash::from_bits(7)),
        ..Facts::bare(path.into(), MediaKind::Photo, hash(label))
    }
}

fn video(path: &str, label: u8, bytes: u64) -> Facts {
    let utc = Some(UtcSecond::from_unix(1_710_000_000));
    Facts { bytes, utc, ..Facts::bare(path.into(), MediaKind::Video, hash(label)) }
}

fn judged(library: &[Facts], takeout: &[Facts]) -> Vec<Verdict> {
    let all = judge_among(takeout, judge(library, takeout));
    all.into_iter().map(|judgement| judgement.verdict).collect()
}

fn poorer_than(best: &str) -> Verdict {
    Verdict::Review { doubt: Doubt::Poorer, candidates: vec![best.into()] }
}

#[test]
fn of_two_accounts_versions_of_a_photo_the_better_is_imported() {
    let takeout = [photo("ann/a.jpg", 1, 1000), photo("ben/a.jpg", 2, 4000)];
    assert_eq!(judged(&[], &takeout), [poorer_than("ben/a.jpg"), Verdict::Import]);
    let squeezed = Facts { bytes: 999, ..photo("ben/a.jpg", 2, 1000) };
    let takeout = [photo("ann/a.jpg", 1, 1000), squeezed];
    assert_eq!(judged(&[], &takeout), [Verdict::Import, poorer_than("ann/a.jpg")], "by name");
}

#[test]
fn a_burst_and_an_edited_version_are_all_kept() {
    let frames = [photo("a1.jpg", 1, 1000), photo("a2.jpg", 2, 1000)];
    assert_eq!(judged(&[], &frames), [Verdict::Import, Verdict::Import]);
    let edited = [photo("a.jpg", 1, 4000), photo("a-edited.jpg", 2, 1000)];
    assert_eq!(judged(&[], &edited), [Verdict::Import, Verdict::Import]);
    let unlike =
        Facts { visual: Some(VisualHash::from_bits(u64::MAX)), ..photo("b/a.jpg", 2, 1000) };
    assert_eq!(judged(&[], &[photo("a.jpg", 1, 4000), unlike]), [Verdict::Import, Verdict::Import]);
    let square = Facts { shape: Dimensions::try_new(1000, 1000), ..photo("b/a.jpg", 2, 1000) };
    let both = [photo("a.jpg", 1, 4000), square];
    assert_eq!(judged(&[], &both), [Verdict::Import, Verdict::Import], "of another shape");
}

#[test]
fn an_edited_version_is_never_taken_for_the_original_there() {
    let library = [photo("a.jpg", 1, 1000)];
    let verdicts = judged(&library, &[photo("a-edited.jpg", 2, 1000)]);
    assert!(matches!(verdicts[..], [Verdict::Review { doubt: Doubt::Burst, .. }]));
}

#[test]
fn a_whole_or_moving_version_is_better_than_a_larger_one() {
    let cut = Facts { cut_short: true, ..photo("ann/a.jpg", 1, 4000) };
    let takeout = [cut, photo("ben/a.jpg", 2, 1000)];
    assert_eq!(judged(&[], &takeout), [poorer_than("ben/a.jpg"), Verdict::Import]);
    let moving = Facts { clip: Some(hash(9)), ..photo("ben/a.jpg", 2, 1000) };
    let takeout = [photo("ann/a.jpg", 1, 1000), moving];
    assert_eq!(judged(&[], &takeout), [poorer_than("ben/a.jpg"), Verdict::Import]);
}

#[test]
fn of_two_versions_of_a_recording_the_larger_is_imported() {
    let takeout = [video("ann/v.mp4", 1, 10), video("ben/w.mp4", 2, 20)];
    assert_eq!(judged(&[], &takeout), [poorer_than("ben/w.mp4"), Verdict::Import]);
    let verdicts = judged(&[video("mine.mp4", 3, 5)], &takeout[..1]);
    let candidates = vec!["mine.mp4".into()];
    assert_eq!(verdicts, [Verdict::Review { doubt: Doubt::Recording, candidates }]);
    let undated = [1, 2].map(|label| Facts { utc: None, ..video("v.mp4", label, 1) });
    assert_eq!(judged(&undated[..1], &undated[1..]), [Verdict::Import], "no time to go by");
}

#[test]
fn a_clip_goes_with_the_photo_that_holds_it_and_is_kept_without_one() {
    let clip = Facts::bare("a.MP".into(), MediaKind::Video, hash(9));
    let moving = Facts { clip: Some(hash(9)), ..photo("a.MP.jpg", 1, 4000) };
    let both = [clip.clone(), moving.clone()];
    assert_eq!(judged(&[], &both), [Verdict::Redundant { of: "a.MP.jpg".into() }, Verdict::Import]);
    assert_eq!(judged(&[], &[clip, photo("a.MP.jpg", 1, 4000)])[0], Verdict::Import);
    assert!(matches!(judged(&[moving], &both[..1])[..], [Verdict::Covered { .. }]));
    let still = [photo("mine.jpg", 2, 4000)];
    let verdicts = judged(&still, &both);
    let of = "a.MP.jpg".into();
    assert_eq!(verdicts[0], Verdict::Redundant { of }, "the photo in doubt decides for it");
    let richer = Verdict::Review { doubt: Doubt::Richer, candidates: vec!["mine.jpg".into()] };
    assert_eq!(verdicts[1], richer, "it moves, and the one there does not");
}

#[test]
fn only_new_photos_that_met_are_looked_at() {
    let takeout = [
        photo("ann/a.jpg", 1, 9),
        photo("ben/a.jpg", 2, 9),
        photo("c-edited.jpg", 3, 9),
        video("v.mp4", 4, 1),
        video("w.mp4", 5, 1),
    ];
    let met = met_again(&takeout, &judge(&[], &takeout));
    assert_eq!(met, BTreeSet::from(["ann/a.jpg".into(), "ben/a.jpg".into()]));
}
