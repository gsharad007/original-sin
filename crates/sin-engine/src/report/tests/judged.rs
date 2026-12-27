use sin_core::{Facts, Judgement};

use super::*;

fn facts(path: &str, content: u8, width: u32) -> Facts {
    let content = ContentHash::from_bytes([content; 32]);
    let bare = Facts::bare(path.into(), sin_core::MediaKind::Photo, content);
    Facts { shape: sin_core::Dimensions::try_new(width, 100), ..bare }
}

/// The report's words on a file `q` of the Takeout: why it is copied or not,
/// what it relates to, and all it was judged by.
fn told(verdict: Verdict, action: &Action) -> Vec<String> {
    let scan = Scan {
        library: vec![facts("l", 1, 100)],
        takeout: vec![facts("q", 2, 200), facts("t", 3, 300)],
        judgements: vec![Judgement { takeout: "q".into(), verdict }],
        ..Scan::default()
    };
    let mut row = table_with((&scan, std::slice::from_ref(action)), None).remove(0);
    row.drain(4..6);
    row.drain(2..).collect()
}

fn review(doubt: Doubt, candidate: &str) -> Verdict {
    Verdict::Review { doubt, candidates: vec![candidate.into()] }
}

fn hash(byte: u8) -> String {
    ContentHash::from_bytes([byte; 32]).to_string()
}

#[test]
fn a_better_version_chosen_says_so_with_its_merits_and_hashes() {
    let copy = Action::Copy(CopyJob { from: "q".into(), ..job("q") });
    let richer = "Takeout copy is higher quality than your original";
    let (q, l, t) = (hash(2), hash(1), hash(3));
    let chosen = "reviewer chose the Takeout's";
    assert_eq!(
        told(review(Doubt::Richer, "l"), &copy),
        [richer, "l", "in doubt", chosen, "this: more pixels", &q, &l]
    );
    let poorer = "a better version of it is in the Takeout";
    assert_eq!(
        told(review(Doubt::Poorer, "t"), &copy),
        [poorer, "t", "in doubt", chosen, "related: more pixels", &q, &t]
    );
    let new = ["no original in library", "", "new", "automatic", "", &q, ""];
    assert_eq!(told(Verdict::Import, &copy), new);
    let instead = "copied instead of the file it duplicates";
    let twice = [instead, "t", "twice in the Takeout", "automatic", "", &q, &t];
    assert_eq!(told(Verdict::Redundant { of: "t".into() }, &copy), twice);
}

#[test]
fn what_is_not_copied_says_who_decided_and_beside_what() {
    let (q, l) = (hash(2), hash(1));
    let kept = "reviewer kept the original";
    assert_eq!(
        told(review(Doubt::Same, "l"), &skip("q", SkipReason::KeptOriginal)),
        [kept, "l", "in doubt", kept, "this: more pixels", &q, &l]
    );
    let left = told(Verdict::Import, &skip("q", SkipReason::LeftOut));
    assert_eq!(left[..4], ["left out by the reviewer", "", "new", "reviewer left it out"]);
    let by = || PathBuf::from("l");
    let covered = told(Verdict::Covered { by: by() }, &skip("q", SkipReason::Covered { by: by() }));
    let same = "original exists (identical bytes)";
    assert_eq!(covered, [same, "l", "in the library", "automatic", "", &q, &l]);
    let waits = told(review(Doubt::Same, "l"), &decide("q", Doubt::Same, &["l"]));
    assert_eq!(waits[3], "waits for the reviewer");
}
