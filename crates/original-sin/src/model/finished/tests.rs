use sin_core::{ContentHash, CopyJob, Extras, Layout};
use sin_engine::{Copied, CopyError, Thoroughness};

use super::*;

fn job(name: &str) -> CopyJob {
    CopyJob {
        from: name.into(),
        to: name.into(),
        stamp: None,
        taken: None,
        content: ContentHash::from_bytes([1; 32]),
        bytes: 1,
        place: None,
        caption: None,
    }
}

/// What is left to add to two photos copied and one already there, once the
/// copies went like this.
fn gained(results: Vec<Result<Copied, CopyError>>) -> Vec<String> {
    let request = ScanRequest {
        library: "/photos".into(),
        takeout: "/takeout".into(),
        layout: Layout::YearDay,
        depth: Thoroughness::Quick,
    };
    let jobs = ["a.jpg", "b.jpg"].map(job);
    let actions = jobs.iter().cloned().map(Action::Copy).collect();
    let outcomes =
        jobs.into_iter().zip(results).map(|(job, result)| Outcome { job, result }).collect();
    let favorite = Extras { favorite: true, ..Extras::default() };
    let photos = ["a.jpg", "b.jpg", "old.jpg"].map(|photo| (photo.into(), favorite.clone()));
    let finished = Finished::new(request, actions, outcomes).gaining(photos.into());
    assert_eq!(finished.summary().brings.favorites, finished.gains.len());
    finished.gains.keys().map(|photo| photo.display().to_string()).collect()
}

const COPIED: Copied = Copied { metadata_restored: false };

#[test]
fn every_photo_in_the_library_gains_what_was_said_of_it() {
    assert_eq!(gained(vec![Ok(COPIED), Ok(COPIED)]), ["a.jpg", "b.jpg", "old.jpg"]);
}

#[test]
fn a_photo_that_could_not_be_copied_gains_nothing() {
    assert_eq!(gained(vec![Ok(COPIED), Err(CopyError::Mismatch)]), ["a.jpg", "old.jpg"]);
}

#[test]
fn a_run_stopped_early_adds_only_to_what_it_copied() {
    assert_eq!(gained(vec![Ok(COPIED)]), ["a.jpg"]);
    assert_eq!(gained(vec![]), Vec::<String>::new());
}
