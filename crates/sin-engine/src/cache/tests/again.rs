//! Scans that find all as it was.

use super::*;

#[test]
fn copies_are_kept_beside_what_this_version_kept_and_no_other() {
    let folder = tempfile::tempdir().expect("temp");
    let kept = || Cache::load(Some(&saved(folder.path())));
    let copy = |name: &str| (item(name, 5), known(name));
    let both = kept().with(&[copy("b.jpg")]).expect("to keep");
    assert!(both.lookup(&item("b.jpg", 5)).is_some());
    assert_eq!(both.entries.len(), kept().entries.len() + 1);
    assert!(kept().with(&[]).is_none(), "nothing new");
    assert!(Cache { older: Some(12), ..kept() }.with(&[copy("b.jpg")]).is_none());
}

#[test]
fn what_is_kept_already_is_not_kept_over_again() {
    let folder = tempfile::tempdir().expect("temp");
    let kept = || Cache::load(Some(&saved(folder.path())));
    let read = |name: &str| Cache::remembering(&[item(name, 4321)], &[known(name)]);
    assert!(read("a.jpg").is_kept_in(&kept()) && !read("b.jpg").is_kept_in(&kept()));
    assert!(!read("a.jpg").is_kept_in(&Cache { older: Some(12), ..kept() }), "in another form");
    assert!(!Cache::default().is_kept_in(&Cache::default()), "there may be no file yet");
}
