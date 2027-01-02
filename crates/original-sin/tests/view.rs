//! What the merge's screens show, drawn headless.

mod common;
#[path = "view/reviewing.rs"]
mod reviewing;

use common::{chosen, found};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use original_sin::model::{
    Bucket, Filter, Findings, Finished, Model, Msg, ScanEnd, ScanRequest, Screen, Seen,
};
use original_sin::view::view;
use sin_core::{Action, Choice, ContentHash, CopyJob};
use sin_engine::{Copied, CopyError, Outcome};

fn harness(model: Model) -> Harness<'static, Model> {
    Harness::builder().with_size(egui::vec2(1100.0, 720.0)).build_ui_state(
        |ui, model: &mut Model| {
            for msg in view(model, ui) {
                drop(model.step(msg));
            }
        },
        model,
    )
}

/// The findings, once what was asked is drawn and the preview has come.
fn settled<'a>(harness: &'a mut Harness<'static, Model>) -> Option<&'a Findings> {
    harness.run_steps(2);
    settle(harness);
    harness.run();
    match &harness.state().screen {
        Screen::Findings(findings) => Some(findings),
        _ => None,
    }
}

fn settle(harness: &mut Harness<'static, Model>) {
    let selected = match &harness.state().screen {
        Screen::Findings(findings) => findings.selected.clone().map(|path| {
            let beside = findings.beside(&path);
            [Some(path), beside]
        }),
        _ => None,
    };
    for path in selected.into_iter().flatten().flatten() {
        drop(harness.state_mut().step(Msg::PreviewReady(path, None)));
    }
}

fn judged(import: u8, covered: u8, doubtful: u8) -> Model {
    found(common::scan_with(import, covered, doubtful))
}

#[test]
fn setup_offers_both_folders_and_nothing_to_find_yet() {
    let mut harness = harness(Model::default());
    harness.get_by_label("Your library");
    harness.get_by_label("Import from");
    harness.get_by_label("Find new photos").click();
    harness.run();
    assert!(matches!(harness.state().screen, Screen::Setup(_)), "nothing to look through yet");
}

#[test]
fn scan_button_starts_scanning_once_both_folders_are_chosen() {
    let mut harness = harness(chosen());
    harness.get_by_label("Find new photos").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().screen, Screen::Scanning(_)));
}

#[test]
fn findings_summarise_the_scan_with_text_not_only_colour() {
    let harness = harness(judged(3, 2, 2));
    harness.get_by_label("for you to decide");
    harness.get_by_label("new");
    harness.get_by_label("already in your library");
}

/// Copies the three photos, which must ask `question` before it starts.
fn copies_once_asked(mut harness: Harness<'static, Model>, question: &str) {
    harness.get_by_label("Copy 3 photos").click();
    harness.run();
    assert!(settled(&mut harness).is_some(), "nothing is copied before the answer");
    harness.get_by_label(question);
    harness.get_by_label("Yes, copy").click();
    harness.run_steps(2);
    assert!(
        matches!(harness.state().screen, Screen::Absolving(_)),
        "the answer starts the copying"
    );
}

#[test]
fn copying_asks_first_even_with_nothing_left_to_decide() {
    let harness = harness(judged(3, 0, 0));
    harness.get_by_label_contains("into /photos");
    copies_once_asked(harness, "Copy 3 photos?");
}

#[test]
fn albums_and_favourites_are_added_to_photos_already_there_once_asked() {
    let mut model = chosen();
    drop(model.step(Msg::StartScan));
    drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(common::telling_scan(2))))));
    let mut harness = harness(model);
    let said = "Adds 1 album and 2 favourites to photos you already have.";
    harness.get_by_label(said);
    harness.get_by_label("Add details").click();
    harness.run_steps(3);
    harness.get_by_label("Add these details?");
    assert_eq!(harness.get_all_by_label(said).count(), 2, "asked with what it adds");
    harness.get_by_label("Yes, add").click();
    harness.run_steps(3);
    drop(harness.state_mut().step(Msg::Absolved(vec![])));
    harness.run_steps(3);
    harness.get_by_label("1 album and 2 favourites added");
}

#[test]
fn copying_says_how_many_undecided_photos_it_leaves_out() {
    let harness = harness(judged(3, 0, 2));
    harness.get_by_label("Review 2 photos");
    copies_once_asked(harness, "Copy 3 photos? 2 undecided will be left out.");
}

#[test]
fn setup_offers_a_zip_picker_for_the_takeout() {
    let harness = harness(Model::default());
    harness.get_by_label("Choose zip\u{2026}");
}

#[test]
fn a_higher_quality_takeout_copy_is_flagged_and_can_be_imported_in_bulk() {
    let mut model = chosen();
    drop(model.step(Msg::StartScan));
    drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(common::richer_scan(2))))));
    let mut harness = harness(model);
    harness.get_by_label("for you to decide").click();
    harness.run_steps(2);
    settle(&mut harness);
    harness.run();
    harness.get_by_label("more pixels");
    harness.get_by_label("Import those of higher quality (2)").click();
    let findings = settled(&mut harness).expect("findings");
    assert_eq!(findings.tally.undecided, 0);
    assert_eq!(findings.tally.copies, 2);
}

fn job(name: &str) -> CopyJob {
    CopyJob {
        from: format!("t/{name}").into(),
        to: format!("2024/{name}").into(),
        stamp: None,
        taken: None,
        clock: None,
        content: ContentHash::from_bytes([1; 32]),
        bytes: 1000,
        place: None,
        caption: None,
    }
}

fn copied(name: &str, details_kept: bool) -> Outcome {
    Outcome { job: job(name), result: Ok(Copied { details_kept }) }
}

fn failed(name: &str, reason: &str) -> Outcome {
    Outcome { job: job(name), result: Err(CopyError::Io(std::io::Error::other(reason.to_owned()))) }
}

fn done(planned: usize, outcomes: Vec<Outcome>) -> Model {
    let request = ScanRequest::new("/photos".into(), "/takeout".into());
    let actions = (0..planned).map(|n| Action::Copy(job(&format!("p{n}.jpg")))).collect();
    Model::new(Screen::Finished(Finished::new(request, actions, outcomes)))
}

type Logged = (Model, Vec<String>);

fn logging(model: Model) -> Harness<'static, Logged> {
    Harness::builder().with_size(egui::vec2(1100.0, 720.0)).build_ui_state(
        |ui, state: &mut Logged| {
            for msg in view(&state.0, ui) {
                state.1.push(format!("{msg:?}"));
                drop(state.0.step(msg));
            }
        },
        (model, Vec::new()),
    )
}

#[test]
fn a_clean_run_is_declared_absolved_with_its_totals() {
    let harness = harness(done(2, vec![copied("a.jpg", false), copied("b.jpg", false)]));
    harness.get_by_label("All in.");
    harness.get_by_label_contains("2 photos copied");
    assert!(harness.query_by_label_contains("failed").is_none());
    assert!(harness.query_by_label_contains("cancelled").is_none());
    assert!(harness.query_by_label_contains("capture time").is_none());
}

#[test]
fn details_kept_beside_copies_are_reported() {
    let harness = harness(done(2, vec![copied("a.jpg", true), copied("b.jpg", false)]));
    harness.get_by_label_contains("1 photo had their capture time");
}

#[test]
fn failures_are_listed_with_their_reason() {
    let harness = harness(done(2, vec![copied("a.jpg", false), failed("bad.jpg", "disk full")]));
    harness.get_by_label("Done, with problems.");
    harness.get_by_label("1 photo failed");
    harness.get_by_label("t/bad.jpg: disk full");
}

#[test]
fn a_cancelled_run_says_how_many_were_left_out() {
    let harness = harness(done(3, vec![copied("a.jpg", false)]));
    let title = harness.get_by_label("Not everything was copied.").rect();
    let copied = harness.get_by_label_contains("1 photo copied").rect();
    let left = harness.get_by_label("2 photos not copied because the run was cancelled").rect();
    assert!(title.bottom() <= copied.top() && copied.bottom() <= left.top(), "in that order");
    assert!(harness.query_by_label("All in.").is_none());
}

#[test]
fn files_that_could_not_be_read_are_not_passed_over_at_the_end() {
    let mut model = done(1, vec![copied("a.jpg", false)]);
    if let Screen::Finished(finished) = &mut model.screen {
        finished.unread = 2;
    }
    let harness = harness(model);
    harness.get_by_label("Done, with problems.");
    harness.get_by_label("2 photos could not be read");
}

#[test]
fn the_finished_screen_offers_to_open_export_and_restart() {
    let mut harness = logging(done(1, vec![copied("a.jpg", false)]));
    harness.get_by_label("Show the new photos").click();
    harness.run_steps(2);
    harness.get_by_label("Open folder").click();
    harness.run_steps(2);
    harness.get_by_label("Save a report\u{2026}").click();
    harness.run_steps(2);
    assert_eq!(harness.state().1, ["ShowNew", "OpenLibrary", "ExportReport"]);
    harness.get_by_label("Import more").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().0.screen, Screen::Setup(_)));
}

#[test]
fn a_run_that_filled_the_disk_says_so() {
    let full = CopyError::Io(std::io::ErrorKind::StorageFull.into());
    let ended = Outcome { job: job("a.jpg"), result: Err(full) };
    let harness = harness(done(3, vec![ended]));
    harness.get_by_label_contains("2 photos not copied because the disk is full");
}

/// The library's disk having this much free.
fn with_room(model: &mut Model, free: u64) {
    let seen = Seen { library: "/photos".into(), layout: None, free: Some(free) };
    drop(model.step(Msg::LibrarySeen(seen)));
}

#[test]
fn too_little_room_is_said_and_nothing_can_be_copied_until_there_is_more() {
    let mut model = judged(3, 0, 0);
    with_room(&mut model, 1000);
    let mut harness = harness(model);
    harness.get_by_label("1.9 KB too little room for the 2.9 KB into /photos");
    harness.get_by_label("Copy 3 photos").click();
    harness.run();
    harness.get_by_label_contains("The disk has only 1000 B free.");
    harness.get_by_label("Yes, copy").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().screen, Screen::Findings(_)));
    with_room(harness.state_mut(), 9000);
    harness.run();
    harness.get_by_label("The disk has 8.7 KB free.");
    harness.get_by_label("Yes, copy").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().screen, Screen::Absolving(_)));
}

#[test]
fn what_is_listed_can_be_left_out_and_is_counted() {
    let mut harness = harness(judged(3, 0, 0));
    drop(harness.state_mut().step(Msg::Narrow("t/i1".into())));
    harness.run();
    harness.get_by_label("Leave out all listed").click();
    harness.run_steps(2);
    harness.get_by_label("Left out");
    harness.get_by_label("1.9 KB into /photos, 1 left out");
    harness.get_by_label("Bring all listed").click();
    harness.run_steps(2);
    harness.get_by_label("Copy 3 photos");
    drop(harness.state_mut().step(Msg::Narrow(String::new())));
    drop(harness.state_mut().step(Msg::Select("t/i2.jpg".into())));
    harness.run();
    harness.get_by_label("Leave out (K)").click();
    harness.run_steps(2);
    harness.get_by_label("Copy 2 photos");
    harness.get_by_label("Bring (I)").click();
    harness.run_steps(2);
    harness.get_by_label("Copy 3 photos");
}

#[test]
fn the_list_moves_to_show_the_file_picked() {
    let mut harness = harness(judged(90, 0, 0));
    assert!(harness.query_by_label_contains("i89.jpg").is_none());
    drop(harness.state_mut().step(Msg::Select("t/i89.jpg".into())));
    harness.run_steps(20);
    assert!(harness.query_all_by_label_contains("i89.jpg").next().is_some());
}

#[test]
fn a_list_scrolled_away_from_the_file_picked_stays_there() {
    let mut harness = harness(judged(90, 0, 0));
    drop(harness.state_mut().step(Msg::Select("t/i89.jpg".into())));
    harness.run_steps(20);
    assert!(harness.query_all_by_label_contains("i0.jpg").next().is_none());
    harness.event(egui::Event::PointerMoved(egui::pos2(500.0, 400.0)));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 9000.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    harness.run_steps(40);
    assert!(harness.query_all_by_label_contains("i0.jpg").next().is_some());
}

#[test]
fn empty_files_are_counted() {
    let mut scan = common::scan_with(1, 0, 0);
    let empty = |n: u8| sin_engine::Unreadable::new(format!("/photos/e{n}.jpg"), &"it is empty");
    scan.unreadable.extend((0..21).map(empty));
    let model = found(scan);
    let harness = harness(model);
    harness.get_by_label("21 empty or unreadable");
}

#[test]
fn a_poorer_version_in_the_import_is_put_beside_the_better() {
    let mut scan = common::scan_with(2, 0, 0);
    let (doubt, candidates) = (sin_core::Doubt::Poorer, vec!["t/i1.jpg".into()]);
    scan.judgements[0].verdict = sin_core::Verdict::Review { doubt, candidates };
    let model = found(scan);
    let mut harness = harness(model);
    harness.get_by_label("a better version of it is in this import");
    harness.get_by_label("Review 1 photo").click();
    harness.run_steps(2);
    settle(&mut harness);
    drop(harness.state_mut().step(Msg::PreviewReady("t/i1.jpg".into(), None)));
    harness.run();
    harness.get_by_label("The better version, also in this import");
    harness.get_by_label_contains("i1.jpg");
}

#[test]
fn copying_says_what_comes_with_the_photos() {
    let mut scan = common::telling_scan(1);
    let more = common::scan_with(1, 0, 0);
    scan.takeout.extend(more.takeout);
    scan.judgements.extend(more.judgements);
    let harness = harness(found(scan));
    harness.get_by_label_contains(" with 1 album and 1 favourite, into /photos");
}

#[test]
fn a_doubt_decided_says_so_and_what_became_of_it() {
    const DECIDED: &str = "Decided. Choose again to change your mind.";
    let mut harness = harness(judged(0, 0, 2));
    drop(harness.state_mut().step(Msg::Select("t/d0.jpg".into())));
    drop(harness.state_mut().step(Msg::Show(Filter::Only(Bucket::NeedsReview))));
    assert!(settled(&mut harness).is_some());
    assert!(harness.query_by_label(DECIDED).is_none());
    drop(harness.state_mut().step(Msg::Decide(Choice::KeepOriginal)));
    drop(harness.state_mut().step(Msg::Select("t/d0.jpg".into())));
    assert!(settled(&mut harness).is_some());
    harness.get_by_label(DECIDED);
}

#[test]
fn choosing_one_zip_of_several_says_that_there_are_more() {
    let mut model = chosen();
    drop(model.step(Msg::Picked(original_sin::model::Side::Takeout, "/exports/a-1.zip".into())));
    drop(model.step(Msg::PartsCounted("/exports/a-1.zip".into(), common::parts(1, vec![]))));
    let mut harness = harness(model);
    assert!(harness.query_by_label_contains("compared together").is_none());
    drop(
        harness
            .state_mut()
            .step(Msg::PartsCounted("/exports/a-1.zip".into(), common::parts(23, vec![4]))),
    );
    harness.run();
    harness.get_by_label(
        "All 23 zips of this export are compared together. Zip 4 is not in the folder.",
    );
    harness.get_by_label("All zips of the export together").click();
    harness.run();
    harness.get_by_label_contains("Only this one of the export's 23 zips");
}

#[test]
fn a_copy_that_takes_the_place_of_one_left_out_says_where_it_goes() {
    let mut scan = common::scan_with(2, 0, 0);
    scan.judgements[1].verdict = sin_core::Verdict::Redundant { of: "t/i0.jpg".into() };
    let mut harness = harness(found(scan));
    harness.get_by_label("same file as t/i0.jpg");
    drop(harness.state_mut().step(Msg::Narrow("i0".into())));
    drop(harness.state_mut().step(Msg::DecideListed(Choice::KeepOriginal)));
    drop(harness.state_mut().step(Msg::Narrow("i1".into())));
    harness.run();
    assert!(harness.query_by_label_contains("same file").is_none());
    assert!(harness.query_all_by_label_contains("i0.jpg").next().is_some(), "by the same name");
}

#[test]
fn a_list_with_nothing_left_to_decide_does_not_say_that_all_is_decided() {
    let mut harness = harness(judged(0, 0, 2));
    drop(harness.state_mut().step(Msg::Show(Filter::Only(Bucket::NeedsReview))));
    drop(harness.state_mut().step(Msg::Narrow("nowhere".into())));
    harness.run();
    harness.get_by_label("Nothing left to decide in this list.");
    drop(harness.state_mut().step(Msg::DecideAll(Choice::KeepOriginal)));
    harness.run();
    harness.get_by_label("All decided.");
}

#[test]
fn the_choices_for_a_list_fit_the_smallest_window_and_leave_out_edited_versions() {
    let mut scan = common::scan_with(2, 0, 0);
    for (at, name) in ["t/x.jpg", "t/x-edited.jpg"].into_iter().enumerate() {
        scan.takeout[at].path = name.into();
        scan.takeout[at].utc = Some(sin_core::UtcSecond::from_unix(1));
        scan.judgements[at].takeout = name.into();
    }
    scan.unreadable = vec![sin_engine::Unreadable::new("e.jpg", &"it is empty")];
    let mut harness = harness(found(scan));
    harness.set_size(egui::vec2(860.0, 560.0));
    harness.run();
    for label in ["Bring all listed", "Leave out edited", "1 empty or unreadable"] {
        assert!(harness.get_by_label(label).rect().right() <= 860.0, "{label}");
    }
    harness.get_by_label("Leave out edited").click();
    harness.run();
    assert!(harness.get_by_label("Leave out edited").accesskit_node().is_disabled());
    let Screen::Findings(findings) = &harness.state().screen else { panic!("still there") };
    assert_eq!((findings.tally.edited, findings.jobs().len()), (0, 1));
}
