use std::path::Path;

use sin_catalog::shares::Share;

use super::*;
use crate::app::library::testing::library;
use crate::app::library::{Field, Msg as LibraryMsg, Viewer, edit, folders, naming, tools};

fn run(library: &mut Library, msg: Msg) -> Vec<Cmd> {
    library.organise(msg)
}

fn ok(path: &str) -> Outcome {
    (path.into(), Ok(()))
}

fn moves(pairs: &[(&str, &str)]) -> Job {
    Job::Relocate(pairs.iter().map(|(from, to)| (from.into(), to.into())).collect())
}

fn files(root: &str, job: Job) -> Cmd {
    Cmd::Organise { root: root.into(), job }
}

/// Picks `folder` in the folder dialog that Move opened.
fn pick(library: &mut Library, folder: &str) -> Vec<Cmd> {
    library.on(LibraryMsg::Tool(tools::Msg::Picked(Purpose::MoveTo, folder.into())))
}

/// What the status line calls the moving under way.
fn under_way(library: &Library) -> Option<&'static str> {
    library.tasks.get(Kind::Organise).map(|task| task.name)
}

#[test]
fn moving_asks_for_a_folder_then_asks_to_be_sure() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.focus = Some(0);
    assert_eq!(run(&mut library, Msg::Move), [Cmd::PickFolder(Purpose::MoveTo)]);
    assert_eq!(pick(&mut library, "/lib/trips"), Vec::<Cmd>::new());
    let ask = library.organising.ask.clone().expect("asked");
    assert_eq!(ask.question, "Move a.jpg to trips?");
    assert_eq!((ask.job, ask.action), (Asked::Files(moves(&[("a.jpg", "trips/a.jpg")])), "Move"));
    assert!(library.organising.asking());
}

#[test]
fn the_catalog_follows_a_move_at_once_and_reports_when_done() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.selected = [0, 1].into();
    drop(pick(&mut library, "/lib/trips"));
    let commands = run(&mut library, Msg::Confirm);
    let job = moves(&[("b.jpg", "trips/b.jpg"), ("a.jpg", "trips/a.jpg")]);
    assert_eq!(commands.first(), Some(&files("/lib", job)));
    assert!(library.catalog.find(Path::new("trips/b.jpg")).is_some());
    assert!(library.organising.ask.is_none() && !library.ready());
    assert_eq!(under_way(&library), Some("Moving files"));
    drop(run(&mut library, Msg::Done(vec![ok("a.jpg"), ok("b.jpg")])));
    assert_eq!(library.notice.as_deref(), Some("Moved 2 photos."));
    assert!(library.ready() && under_way(&library).is_none());
}

#[test]
fn folders_outside_the_library_or_where_the_photos_are_are_refused() {
    let mut library = library(&["a.jpg"]);
    library.focus = Some(0);
    for folder in ["/elsewhere", "/lib/.original-sin/thumbs"] {
        drop(pick(&mut library, folder));
        let refused = Some("Choose a folder inside the library or one added to it.");
        assert_eq!(library.notice.as_deref(), refused);
    }
    drop(pick(&mut library, "/lib"));
    assert_eq!(library.notice.as_deref(), Some("They are in that folder already."));
    assert!(library.organising.ask.is_none());
}

#[test]
fn photos_can_move_into_a_folder_added_to_the_library() {
    let mut library = library(&["a.jpg"]);
    library.focus = Some(0);
    library.folders = vec![("/disk".into(), true)];
    drop(pick(&mut library, "/disk/2019"));
    let ask = library.organising.ask.clone().expect("asked");
    assert_eq!(ask.job, Asked::Files(moves(&[("a.jpg", "/disk/2019/a.jpg")])));
}

#[test]
fn photos_can_move_to_the_top_of_the_library() {
    let mut library = library(&["trips/a.jpg"]);
    library.focus = Some(0);
    drop(pick(&mut library, "/lib"));
    let ask = library.organising.ask.clone().expect("asked");
    assert_eq!(ask.question, "Move a.jpg to the top of the library?");
    assert_eq!(ask.job, Asked::Files(moves(&[("trips/a.jpg", "a.jpg")])));
}

/// Has the move of `a.jpg` fail on disk.
fn refuse(library: &mut Library) {
    let failed = ("a.jpg".into(), Err("the disk is full".to_owned()));
    drop(run(library, Msg::Done(vec![failed])));
}

#[test]
fn a_move_that_fails_on_disk_is_put_back() {
    let mut library = library(&["a.jpg"]);
    library.focus = Some(0);
    drop(pick(&mut library, "/lib/trips"));
    drop(run(&mut library, Msg::Confirm));
    refuse(&mut library);
    assert!(library.catalog.find(Path::new("a.jpg")).is_some());
    let said = "Moved 0 photos. 1 could not be: a.jpg (the disk is full).";
    assert_eq!(library.notice.as_deref(), Some(said));
}

#[test]
fn a_photo_is_not_moved_onto_one_already_in_the_library() {
    let mut library = library(&["a.jpg", "trips/a.jpg"]);
    library.focus = library.catalog.find(Path::new("a.jpg"));
    drop(pick(&mut library, "/lib/trips"));
    assert_eq!(run(&mut library, Msg::Confirm).first(), Some(&files("/lib", moves(&[]))));
    drop(run(&mut library, Msg::Done(Vec::new())));
    let there = Path::new("trips").join("a.jpg");
    let said = format!(
        "Moved 0 photos. 1 could not be: a.jpg ({} is already in the library).",
        there.display()
    );
    assert_eq!(library.notice.as_deref(), Some(said.as_str()));
}

#[test]
fn albums_follow_moved_photos_and_are_saved() {
    let mut library = library(&["a.jpg"]);
    library.catalog.albums.add("Trip", [Path::new("a.jpg")]);
    library.focus = Some(0);
    drop(pick(&mut library, "/lib/trips"));
    let commands = run(&mut library, Msg::Confirm);
    let Some(Cmd::SaveAlbums { albums, .. }) = commands.get(1) else { panic!("{commands:?}") };
    assert!(albums.contains("Trip", Path::new("trips/a.jpg")));
}

#[test]
fn a_move_saves_no_album_it_did_not_touch() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.catalog.albums.add("Trip", [Path::new("b.jpg")]);
    let mut share = Share::default();
    share.received_file("9", "b.jpg");
    library.shares.set("Trip", share);
    library.focus = library.catalog.find(Path::new("a.jpg"));
    drop(pick(&mut library, "/lib/trips"));
    assert_eq!(
        run(&mut library, Msg::Confirm),
        [files("/lib", moves(&[("a.jpg", "trips/a.jpg")]))]
    );
}

#[test]
fn undo_after_a_move_keeps_the_moved_photos_in_their_albums() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    let (old, new) = (Path::new("a.jpg"), Path::new("trips/a.jpg"));
    library.catalog.albums.add("Trip", [old]);
    library.focus = library.catalog.find(Path::new("b.jpg"));
    drop(library.edit(edit::Msg::Draft(Field::Album, "Trip".into())));
    drop(library.edit(edit::Msg::Commit(Field::Album)));
    library.focus = library.catalog.find(old);
    drop(pick(&mut library, "/lib/trips"));
    drop(run(&mut library, Msg::Confirm));
    drop(library.undo());
    assert!(library.catalog.albums.contains("Trip", new), "undone since the move");
    refuse(&mut library);
    assert!(library.catalog.albums.contains("Trip", old));
    drop(library.redo());
    assert!(library.catalog.albums.contains("Trip", old), "the move was put back in each step");
}

#[test]
fn shared_albums_know_the_photos_moved() {
    let mut library = library(&["a.jpg"]);
    let mut share = Share::default();
    share.received_file("9", "a.jpg");
    library.shares.set("Trip", share);
    library.focus = Some(0);
    drop(pick(&mut library, "/lib/trips"));
    let commands = run(&mut library, Msg::Confirm);
    let Some(Cmd::SaveShares { shares, .. }) = commands.get(1) else { panic!("{commands:?}") };
    assert_eq!(shares.get("Trip").expect("shared").received["9"], "trips/a.jpg");
    let failed = ("a.jpg".into(), Err("the disk is full".to_owned()));
    let commands = run(&mut library, Msg::Done(vec![failed]));
    assert!(matches!(&commands[..], [Cmd::SaveShares { .. }, ..]), "{commands:?}");
    assert_eq!(library.shares.get("Trip").expect("shared").received["9"], "a.jpg");
}

#[test]
fn undo_after_a_move_shares_an_album_with_the_photos_where_they_are() {
    let mut library = library(&["a.jpg"]);
    library.catalog.albums.add("Trip", [Path::new("a.jpg")]);
    library.recount();
    let mut share = Share::default();
    share.received_file("9", "a.jpg");
    library.shares.set("Trip", share);
    drop(library.naming(naming::Msg::Ask(naming::What::Album("Trip".into()))));
    drop(library.naming(naming::Msg::Type("Rome".into())));
    drop(library.naming(naming::Msg::Confirm));
    library.focus = Some(0);
    drop(pick(&mut library, "/lib/trips"));
    drop(run(&mut library, Msg::Confirm));
    drop(library.undo());
    assert_eq!(library.shares.get("Trip").expect("shared").received["9"], "trips/a.jpg");
}

#[test]
fn what_is_noticed_around_a_move_is_read_only_once_the_files_are_there() {
    let mut library = library(&["a.jpg"]);
    let reads = |commands: &[Cmd]| commands.iter().any(|sent| matches!(sent, Cmd::Open { .. }));
    library.focus = Some(0);
    library.noticed = true;
    run(&mut library, Msg::Move);
    pick(&mut library, "/lib/trips");
    assert!(!reads(&run(&mut library, Msg::Confirm)) && library.noticed, "still on their way");
    assert_eq!(library.folders(folders::Msg::Noticed), [], "nor meanwhile");
    assert!(reads(&run(&mut library, Msg::Done(vec![ok("a.jpg")]))) && !library.noticed);
}

#[test]
fn nothing_chosen_means_nothing_to_ask() {
    let mut library = library(&["a.jpg"]);
    library.focus = None;
    assert_eq!(run(&mut library, Msg::Move), Vec::<Cmd>::new());
    for msg in [Msg::Trash, Msg::Rename, Msg::Confirm, Msg::Template("x".into())] {
        assert_eq!(run(&mut library, msg), Vec::<Cmd>::new());
    }
    assert!(!library.organising.asking());
}

/// Why the pattern typed cannot be used.
fn rename_problem(library: &Library) -> Option<&str> {
    library.organising.renaming.as_ref().and_then(|renaming| renaming.problem.as_deref())
}

#[test]
fn one_photo_is_renamed_from_its_own_name() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.focus = Some(0);
    drop(run(&mut library, Msg::Rename));
    assert_eq!(library.organising.renaming.as_ref().map(|r| r.template.as_str()), Some("a"));
    assert_eq!(rename_problem(&library), Some("Nothing would change."));
    drop(run(&mut library, Msg::Template("b".into())));
    assert_eq!(rename_problem(&library), Some("b.jpg is already in the library."));
    assert_eq!(run(&mut library, Msg::Confirm), Vec::<Cmd>::new());
    drop(run(&mut library, Msg::Template("beach".into())));
    let commands = run(&mut library, Msg::Confirm);
    assert_eq!(commands.first(), Some(&files("/lib", moves(&[("a.jpg", "beach.jpg")]))));
    assert_eq!(under_way(&library), Some("Renaming files"));
    drop(run(&mut library, Msg::Done(vec![ok("a.jpg")])));
    assert_eq!(library.notice.as_deref(), Some("Renamed 1 photo."));
}

#[test]
fn many_photos_are_numbered_in_the_order_shown() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    library.selected = [0, 1, 2].into();
    drop(run(&mut library, Msg::Rename));
    let renaming = library.organising.renaming.clone().expect("open");
    assert_eq!(renaming.template, "{date}-{seq}");
    let names = renaming.names;
    let first = (PathBuf::from("c.jpg"), PathBuf::from("2024-03-03-0001.jpg"));
    assert_eq!((names.len(), names.first()), (3, Some(&first)));
    drop(run(&mut library, Msg::Template("same".into())));
    let twice = "Two photos would both be same.jpg. Add {seq} to number them.";
    assert_eq!(rename_problem(&library), Some(twice));
}

#[test]
fn cancel_closes_either_dialog() {
    let mut library = library(&["a.jpg"]);
    library.focus = Some(0);
    drop(run(&mut library, Msg::Rename));
    assert_eq!(run(&mut library, Msg::Cancel), Vec::<Cmd>::new());
    drop(run(&mut library, Msg::Trash));
    drop(run(&mut library, Msg::Cancel));
    assert!(!library.organising.asking());
}

#[test]
fn binning_asks_then_takes_the_photo_out_and_views_the_next() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    let b = library.catalog.find(Path::new("b.jpg")).expect("b");
    library.viewer = Some(Viewer { compare: vec![0, 1], ..Viewer::new(b) });
    drop(run(&mut library, Msg::Trash));
    let ask = library.organising.ask.clone().expect("asked");
    assert_eq!((ask.question.as_str(), ask.action), ("Move b.jpg to the trash?", "Move to trash"));
    let commands = run(&mut library, Msg::Confirm);
    assert_eq!(commands.first(), Some(&files("/lib", Job::Trash(vec!["b.jpg".into()]))));
    assert_eq!((library.catalog.len(), under_way(&library)), (2, Some("Moving to the trash")));
    let viewing = library.viewer.as_ref().and_then(|v| library.catalog.get(v.at));
    assert_eq!(viewing.map(Entry::name).as_deref(), Some("a.jpg"), "the next one shown");
    assert!(library.viewer.as_ref().is_some_and(|v| v.compare.is_empty()), "and it alone");
    drop(run(&mut library, Msg::Done(vec![ok("b.jpg")])));
    assert_eq!(library.notice.as_deref(), Some("Moved 1 photo to the trash."));
}

#[test]
fn binning_the_last_photo_closes_the_viewer() {
    let mut library = library(&["a.jpg"]);
    library.viewer = Some(Viewer::new(0));
    drop(run(&mut library, Msg::Trash));
    drop(run(&mut library, Msg::Confirm));
    assert!(library.viewer.is_none() && library.focus.is_none());
}

#[test]
fn a_photo_the_trash_refused_comes_back() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.selected = [0, 1].into();
    drop(run(&mut library, Msg::Trash));
    drop(run(&mut library, Msg::Confirm));
    assert!(library.catalog.is_empty());
    let refused = ("b.jpg".into(), Err("no trash here".to_owned()));
    drop(run(&mut library, Msg::Done(vec![ok("a.jpg"), refused])));
    assert!(library.catalog.find(Path::new("b.jpg")).is_some());
    assert_eq!(library.catalog.len(), 1);
    assert!(library.viewer.is_none());
    let said = "Moved 1 photo to the trash. 1 could not be: b.jpg (no trash here).";
    assert_eq!(library.notice.as_deref(), Some(said));
}

#[test]
fn the_viewer_stays_on_its_photo_when_a_binned_one_comes_back() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    let c = library.catalog.find(Path::new("c.jpg")).expect("c");
    library.viewer = Some(Viewer::new(c));
    drop(run(&mut library, Msg::Trash));
    drop(run(&mut library, Msg::Confirm));
    let viewing = |library: &Library| {
        library.viewer.as_ref().and_then(|v| library.catalog.get(v.at)).map(Entry::name)
    };
    let shown = viewing(&library);
    let refused = ("c.jpg".into(), Err("in use".to_owned()));
    drop(run(&mut library, Msg::Done(vec![refused])));
    assert_eq!(viewing(&library), shown);
    assert_eq!(library.catalog.len(), 3);
}

#[test]
fn a_stray_report_changes_nothing() {
    let mut library = library(&["a.jpg"]);
    drop(run(&mut library, Msg::Done(Vec::new())));
    assert_eq!(library.notice.as_deref(), Some("Finished with 0 photos."));
    assert_eq!(library.catalog.len(), 1);
}
