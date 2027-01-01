//! Scans that find all as it was.

use super::*;

#[test]
fn what_is_kept_already_is_not_kept_over_again() {
    let folder = tempfile::tempdir().expect("temp");
    let kept = || Cache::load(Some(&saved(folder.path())));
    let read = |name: &str| Cache::remembering(&[item(name, 4321)], &[known(name)]);
    assert!(read("a.jpg").is_kept_in(&kept()) && !read("b.jpg").is_kept_in(&kept()));
    assert!(!read("a.jpg").is_kept_in(&Cache { older: Some(12), ..kept() }), "in another form");
    assert!(!Cache::default().is_kept_in(&Cache::default()), "there may be no file yet");
}
