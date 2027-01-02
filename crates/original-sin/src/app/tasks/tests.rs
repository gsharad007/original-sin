use std::collections::HashSet;

use super::*;

#[test]
fn every_kind_of_work_has_a_name_of_its_own() {
    let every = [
        Kind::Open,
        Kind::Save,
        Kind::Thumbnails,
        Kind::Export,
        Kind::Sheet,
        Kind::LookAlikes,
        Kind::Places,
        Kind::Picasa,
        Kind::Faces,
        Kind::Things,
        Kind::Writing,
        Kind::Judging,
        Kind::Learn,
        Kind::Print,
        Kind::Collage,
        Kind::Merge,
        Kind::Stitch,
        Kind::Split,
        Kind::Slideshow,
        Kind::Grow,
        Kind::Organise,
        Kind::Compare,
        Kind::Import,
        Kind::Drive,
        Kind::Phone,
        Kind::Backup,
        Kind::Restore,
        Kind::Gallery,
        Kind::Upload,
        Kind::Family,
        Kind::Trim,
    ];
    let names: HashSet<&str> = every.iter().map(|kind| kind.name()).collect();
    assert_eq!(names.len(), every.len(), "no two kinds share a name");
    assert_eq!(Kind::Backup.name(), "Backing up the library");
    assert_eq!(Kind::Family.name(), "Updating shared albums");
}

#[test]
fn different_work_runs_side_by_side_but_each_kind_once() {
    let mut tasks = Tasks::default();
    assert!(tasks.start(Kind::Export, 10));
    assert!(!tasks.start(Kind::Export, 5), "one export at a time");
    assert!(tasks.start_named(Kind::Faces, "Faces", 0));
    assert_eq!(tasks.running().len(), 2);
    assert_eq!(tasks.get(Kind::Faces).map(|t| t.name), Some("Faces"));
    tasks.progress(Kind::Export, 4, 10);
    assert_eq!(tasks.get(Kind::Export).map(|t| (t.done, t.total)), Some((4, 10)));
    tasks.progress(Kind::Export, 10, 10);
    assert!(tasks.is_running(Kind::Export), "an export ends with its answer");
    tasks.finish(Kind::Export);
    tasks.finish(Kind::Faces);
    assert!(tasks.is_empty());
}

#[test]
fn moving_files_waits_for_whatever_reads_them() {
    let mut tasks = Tasks::default();
    assert!(tasks.start(Kind::Export, 1));
    assert!(!tasks.can_start(Kind::Organise));
    assert_eq!(tasks.why_not(Kind::Organise).as_deref(), Some("Exporting has to finish first."));
    assert_eq!(tasks.why_not(Kind::Export).as_deref(), Some("Exporting is already under way."));
    assert!(tasks.start(Kind::Thumbnails, 1), "thumbnails do not mind");
    tasks.finish(Kind::Export);
    assert!(tasks.start(Kind::Organise, 0));
    assert!(!tasks.can_start(Kind::Print) && tasks.can_start(Kind::Drive));
    assert!(!Kind::Organise.stoppable() && Kind::Print.stoppable());
}

#[test]
fn counted_work_starts_and_ends_by_its_count() {
    let mut tasks = Tasks::default();
    tasks.add(Kind::Save, 0);
    assert!(tasks.is_empty());
    tasks.add(Kind::Save, 2);
    tasks.add(Kind::Save, 1);
    tasks.advance(Kind::Save, 2);
    assert_eq!(tasks.get(Kind::Save).map(|t| (t.done, t.total)), Some((2, 3)));
    tasks.advance(Kind::Save, 1);
    assert!(!tasks.is_running(Kind::Save));
    tasks.advance(Kind::Save, 1);
    tasks.progress(Kind::Thumbnails, 0, 0);
    assert!(tasks.is_empty(), "nothing to make, so nothing shown");
    tasks.progress(Kind::Thumbnails, 1, 4);
    tasks.stopping(Kind::Thumbnails);
    assert_eq!(tasks.get(Kind::Thumbnails).map(|t| t.stopping), Some(true));
    tasks.progress(Kind::Thumbnails, 4, 4);
    assert!(tasks.is_empty());
    tasks.progress(Kind::Export, 1, 2);
    assert!(tasks.is_empty(), "an export is started, not counted into being");
}

#[test]
fn another_library_drops_the_work_only_this_one_could_use() {
    let mut tasks = Tasks::default();
    for kind in [Kind::Faces, Kind::Export, Kind::Save, Kind::Thumbnails] {
        assert!(tasks.start(kind, 1));
    }
    assert_eq!(tasks.abandon_library_work(), [Kind::Faces, Kind::Thumbnails]);
    let kept: Vec<_> = tasks.running().iter().map(|task| task.kind).collect();
    assert_eq!(kept, [Kind::Export, Kind::Save]);
}

#[test]
fn a_download_first_is_told_apart_from_the_work_it_is_for() {
    let mut tasks = Tasks::default();
    tasks.start(Kind::Learn, 20_000);
    tasks.fetching(Kind::Learn, (12, 607));
    let told = |tasks: &Tasks| {
        let task = tasks.get(Kind::Learn).expect("under way");
        (task.fetching, task.done, task.total)
    };
    assert_eq!(told(&tasks), (true, 12, 607));
    tasks.progress(Kind::Learn, 1, 20_000);
    assert_eq!(told(&tasks), (false, 1, 20_000));
    tasks.fetching(Kind::Faces, (1, 39));
    assert!(!tasks.is_running(Kind::Faces), "not started by its download");
}
