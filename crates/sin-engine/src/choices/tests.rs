use sin_core::{Doubt, Facts, MediaKind};

use super::*;

fn facts(name: &str, label: u8) -> Facts {
    Facts::bare(name.into(), MediaKind::Photo, ContentHash::from_bytes([label; 32]))
}

/// A library and an export, and three files of it.
fn import() -> ((&'static Path, &'static Path), [Facts; 3]) {
    let files = [facts("a.jpg", 1), facts("b.jpg", 2), facts("c.jpg", 3)];
    ((Path::new("/lib"), Path::new("/export")), files)
}

/// A scan that found these files, none judged.
fn found(library: &[Facts], takeout: &[Facts]) -> Scan {
    Scan {
        library: library.to_vec(),
        takeout: takeout.to_vec(),
        judgements: Vec::new(),
        unreadable: Vec::new(),
        keepsakes: sin_core::Keepsakes::default(),
        reuse: crate::Reuse::default(),
        unkept: None,
    }
}

fn choosing(facts: &Facts, choice: Choice, beside: &[&Facts]) -> Chosen {
    let beside = beside.iter().map(|other| other.content).collect();
    Chosen { path: facts.path.clone(), content: facts.content, choice, beside }
}

#[test]
fn choices_come_back_for_the_files_that_are_still_the_same() {
    let folder = tempfile::tempdir().expect("temp");
    let scans = folder.path().join("scans");
    let (merged, files) = import();
    let choices = [Choice::KeepOriginal, Choice::ImportTakeout, Choice::ImportTakeout];
    let chosen = files.iter().zip(choices).map(|(facts, choice)| choosing(facts, choice, &[]));
    let now = found(&[], &[facts("a.jpg", 1), facts("b.jpg", 9), facts("c.jpg", 3)]);
    assert_eq!(kept_choices(&scans, merged, &now), Kept::default());
    keep_choices(&scans, merged, &chosen.collect::<Vec<_>>()).expect("kept");
    let expected = [("a.jpg".into(), choices[0]), ("c.jpg".into(), choices[2])];
    assert_eq!(kept_choices(&scans, merged, &now).decisions, Decisions::from(expected));
    let other = (merged.1, merged.0);
    assert_eq!(kept_choices(&scans, other, &now), Kept::default(), "another import has its own");
}

#[test]
fn a_file_in_doubt_is_compared_with_what_it_may_be() {
    let judged = |verdict| Judgement { takeout: "a.jpg".into(), verdict };
    let candidates = vec![PathBuf::from("mine.jpg")];
    let doubted = Verdict::Review { doubt: Doubt::Burst, candidates: candidates.clone() };
    assert_eq!(compared_with(&judged(doubted)), candidates);
    assert_eq!(compared_with(&judged(Verdict::Import)), Vec::<PathBuf>::new());
}

/// The files still chosen for when the library and the import hold
/// these, the first of the import being in doubt for those given.
fn still_chosen(
    folder: &Path,
    (library, takeout): (&[Facts], &[Facts]),
    doubted_for: &[&str],
) -> Vec<String> {
    let mut scan = found(library, takeout);
    let candidates: Vec<PathBuf> = doubted_for.iter().map(PathBuf::from).collect();
    let verdict = if candidates.is_empty() {
        Verdict::Import
    } else {
        Verdict::Review { doubt: Doubt::Poorer, candidates }
    };
    scan.judgements = vec![Judgement { takeout: "a.jpg".into(), verdict }];
    let kept = kept_choices(folder, import().0, &scan);
    kept.decisions.into_keys().map(|path| path.display().to_string()).collect()
}

#[test]
fn a_file_left_out_for_one_of_the_library_is_asked_about_once_that_is_gone() {
    let folder = tempfile::tempdir().expect("temp");
    let (merged, files) = import();
    let (mine, other) = (facts("mine.jpg", 8), facts("other.jpg", 9));
    let chosen = [
        choosing(&files[0], Choice::KeepOriginal, &[&mine, &other]),
        choosing(&files[1], Choice::ImportTakeout, &[&mine]),
    ];
    keep_choices(folder.path(), merged, &chosen).expect("kept");
    let left =
        |library: &[Facts], takeout: &[Facts]| still_chosen(folder.path(), (library, takeout), &[]);
    assert_eq!(left(&[mine.clone(), other.clone()], &files), ["a.jpg", "b.jpg"]);
    assert_eq!(left(std::slice::from_ref(&other), &files), ["b.jpg"]);
    let holding = [files[0].clone(), files[1].clone(), mine, other];
    assert_eq!(left(&[], &holding), ["b.jpg"], "elsewhere in the import is not enough");
}

/// Keeps that a file was left out for others, and more for themselves.
fn keep_left_out(folder: &Path, (file, beside): (&Facts, &[&Facts]), out: &[&Facts]) {
    let mut chosen = vec![choosing(file, Choice::KeepOriginal, beside)];
    chosen.extend(out.iter().map(|other| choosing(other, Choice::KeepOriginal, &[])));
    keep_choices(folder, import().0, &chosen).expect("kept");
}

#[test]
fn a_file_left_out_for_a_better_one_is_asked_about_once_that_is_left_out_too() {
    let folder = tempfile::tempdir().expect("temp");
    let (merged, files) = import();
    let keep = |out: &[&Facts]| {
        keep_left_out(folder.path(), (&files[0], &[&files[1]]), out);
    };
    let left = |takeout: &[Facts], doubted_for: &[&str]| {
        still_chosen(folder.path(), (&[], takeout), doubted_for)
    };
    keep(&[&files[2]]);
    assert_eq!(left(&files, &["b.jpg"]), ["a.jpg", "c.jpg"]);
    assert_eq!(left(&files, &["c.jpg"]), ["c.jpg"], "it is not compared with that now");
    keep(&[&files[1]]);
    assert_eq!(left(&files, &["b.jpg"]), ["b.jpg"]);
    let again = [files[0].clone(), files[1].clone(), facts("b2.jpg", 2)];
    assert_eq!(left(&again, &["b.jpg"]), ["a.jpg", "b.jpg"], "a copy of it is brought");
    let brought = choosing(&files[1], Choice::ImportTakeout, &[]);
    let for_it = choosing(&files[0], Choice::KeepOriginal, &[&files[1]]);
    keep_choices(folder.path(), merged, &[for_it, brought]).expect("kept");
    assert_eq!(left(&files, &["b.jpg"]), ["a.jpg", "b.jpg"]);
    let changed = [files[0].clone(), facts("b.jpg", 7)];
    assert_eq!(left(&changed, &["b.jpg"]).len(), 0);
}

#[test]
fn an_edited_version_is_known_to_be_left_out_for_its_original() {
    let folder = tempfile::tempdir().expect("temp");
    let merged = import().0;
    let files = [facts("x.jpg", 1), facts("x-edited.jpg", 2), facts("y.jpg", 3)];
    let taken = Some(sin_core::UtcSecond::from_unix(1_710_000_000));
    let files = files.map(|facts| Facts { utc: taken, ..facts });
    let kept = |beside: &[&Facts], out: &[&Facts], takeout: &[Facts]| {
        keep_left_out(folder.path(), (&files[1], beside), out);
        let kept = kept_choices(folder.path(), merged, &found(&[], takeout));
        (kept.decisions.contains_key(files[1].path()), kept.for_original.len())
    };
    assert_eq!(kept(&[&files[0]], &[], &files), (true, 1));
    assert_eq!(kept(&[], &[], &files), (true, 0), "it was left out for itself");
    assert_eq!(kept(&[&files[0]], &[&files[0]], &files), (false, 0));
    assert_eq!(kept(&[&files[0]], &[], &files[1..]), (false, 0));
    assert_eq!(kept(&[&files[2]], &[], &files), (false, 0), "that is no original of it");
}
