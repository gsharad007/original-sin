//! The merge's scenarios in `features/`.
#![expect(
    clippy::needless_pass_by_value,
    clippy::needless_pass_by_ref_mut,
    clippy::expect_used,
    clippy::panic,
    reason = "cucumber hands steps the world and their arguments in its own shapes, and a scenario stops at the first broken expectation"
)]

use std::path::PathBuf;

use cucumber::{World, given, then, when};
use original_sin::model::{Bucket, Cmd, Filter, Model, Msg, ScanEnd, Screen, Side};
use sin_core::{Action, Choice};
use sin_engine::{Copied, CopyError, Outcome};

#[expect(dead_code, reason = "this test uses only part of the shared support")]
mod common;
use common::{richer_scan, scan_with, telling_scan};

#[derive(Debug, Default, World)]
struct Scene {
    model: Model,
    commands: Vec<Cmd>,
}

fn findings(scene: &Scene) -> &original_sin::model::Findings {
    match &scene.model.screen {
        Screen::Findings(findings) => findings,
        other => panic!("expected findings, got {other:?}"),
    }
}

fn send(scene: &mut Scene, msg: Msg) {
    let issued = scene.model.step(msg);
    scene.commands.extend(issued);
}

#[when(expr = "I pick {string} as the library")]
#[given(expr = "I pick {string} as the library")]
fn pick_library(scene: &mut Scene, path: String) {
    send(scene, Msg::Picked(Side::Library, path.into()));
}

#[when(expr = "I pick {string} as the Takeout")]
fn pick_takeout(scene: &mut Scene, path: String) {
    send(scene, Msg::Picked(Side::Takeout, path.into()));
}

#[given(expr = "folders {string} and {string} are chosen")]
fn folders_chosen(scene: &mut Scene, library: String, takeout: String) {
    pick_library(scene, library);
    pick_takeout(scene, takeout);
}

#[then(expr = "scanning is {word}")]
fn scanning_is(scene: &mut Scene, word: String) {
    let Screen::Setup(setup) = &scene.model.screen else { panic!("not on setup") };
    assert_eq!(
        setup.request().is_some(),
        word == "possible",
        "scanning can start only once both folders are chosen"
    );
}

#[given("the scan has started")]
#[when("I start the scan")]
fn start_scan(scene: &mut Scene) {
    send(scene, Msg::StartScan);
}

#[then("a scan command is issued")]
fn scan_command(scene: &mut Scene) {
    let scans = scene.commands.iter().filter(|c| matches!(c, Cmd::Scan(_))).count();
    assert_eq!(scans, 1, "one scan command");
}

#[when(
    expr = "the scan finds {int} photos to import, {int} already covered and {int} doubtful photos"
)]
fn scan_finds(scene: &mut Scene, import: u8, covered: u8, doubtful: u8) {
    send(scene, Msg::ScanEnded(ScanEnd::Done(Box::new(scan_with(import, covered, doubtful)))));
}

#[given(
    expr = "a finished scan with {int} photos to import, {int} already covered and {int} doubtful photos"
)]
fn finished_scan(scene: &mut Scene, import: u8, covered: u8, doubtful: u8) {
    folders_chosen(scene, "/photos".into(), "/takeout".into());
    start_scan(scene);
    scan_finds(scene, import, covered, doubtful);
}

#[given(expr = "a finished scan of {int} photos already covered that are favourites in an album")]
fn telling_finished(scene: &mut Scene, covered: u8) {
    folders_chosen(scene, "/photos".into(), "/takeout".into());
    start_scan(scene);
    send(scene, Msg::ScanEnded(ScanEnd::Done(Box::new(telling_scan(covered)))));
}

#[then(expr = "the summary says {int} album and {int} favourites were added")]
fn added(scene: &mut Scene, albums: usize, favorites: usize) {
    let Screen::Finished(finished) = &scene.model.screen else { panic!("not finished") };
    let brings = finished.summary().brings;
    assert_eq!((brings.albums, brings.favorites), (albums, favorites), "what was added");
}

#[then(expr = "the findings show {int} to import, {int} to review and {int} already covered")]
fn findings_show(scene: &mut Scene, import: usize, review: usize, covered: usize) {
    let tally = findings(scene).tally;
    assert_eq!(
        (tally.to_import, tally.needs_review, tally.already_have),
        (import, review, covered),
        "the tally of the findings"
    );
}

#[then(expr = "{int} photos are still undecided")]
fn undecided(scene: &mut Scene, count: usize) {
    assert_eq!(findings(scene).tally.undecided, count, "photos still undecided");
}

#[then(expr = "{int} photos will be copied")]
fn will_copy(scene: &mut Scene, count: usize) {
    assert_eq!(findings(scene).tally.copies, count, "photos to be copied");
}

#[when("I show the photos needing review")]
fn show_review(scene: &mut Scene) {
    send(scene, Msg::Show(Filter::Only(Bucket::NeedsReview)));
}

#[then("the first doubtful photo is selected")]
fn first_selected(scene: &mut Scene) {
    let findings = findings(scene);
    assert_eq!(
        findings.selected,
        findings.next_pending(None),
        "the first doubtful photo is selected"
    );
    assert!(findings.selected.is_some(), "a photo is selected");
}

#[when("I keep the original")]
fn keep_original(scene: &mut Scene) {
    send(scene, Msg::Decide(Choice::KeepOriginal));
}

#[when("I import this one")]
fn import_this(scene: &mut Scene) {
    send(scene, Msg::Decide(Choice::ImportTakeout));
}

#[when("I keep every remaining original")]
fn keep_all(scene: &mut Scene) {
    send(scene, Msg::DecideAll(Choice::KeepOriginal));
}

#[when("I confirm without asking")]
#[when("I confirm")]
fn confirm(scene: &mut Scene) {
    send(scene, Msg::Commit);
}

#[when("I ask to absolve")]
fn ask(scene: &mut Scene) {
    send(scene, Msg::AskCommit);
}

#[then("absolution has not started")]
fn not_started(scene: &mut Scene) {
    assert!(matches!(scene.model.screen, Screen::Findings(_)), "the findings stay on screen");
    assert!(
        scene.commands.iter().all(|c| !matches!(c, Cmd::Absolve { .. })),
        "nothing is absolved yet"
    );
}

#[then(expr = "absolution starts with {int} copies")]
fn started(scene: &mut Scene, copies: usize) {
    let jobs = scene
        .commands
        .iter()
        .find_map(|c| if let Cmd::Absolve { jobs, .. } = c { Some(jobs.len()) } else { None });
    assert_eq!(jobs, Some(copies), "the copies absolution starts with");
}

#[when("I cancel the scan")]
fn cancel(scene: &mut Scene) {
    send(scene, Msg::CancelRequested);
}

#[when("the scan reports that it was cancelled")]
fn cancelled(scene: &mut Scene) {
    send(scene, Msg::ScanEnded(ScanEnd::Cancelled));
}

#[then(expr = "the setup remembers {string} and {string}")]
fn remembers(scene: &mut Scene, library: String, takeout: String) {
    let Screen::Setup(setup) = &scene.model.screen else { panic!("not on setup") };
    assert_eq!(setup.library, Some(PathBuf::from(library)), "the library is remembered");
    assert_eq!(setup.takeout, Some(PathBuf::from(takeout)), "the Takeout is remembered");
}

#[when(expr = "the copy finishes with {int} successes and {int} failure")]
fn copy_finishes(scene: &mut Scene, successes: usize, failures: usize) {
    let jobs = scene
        .commands
        .iter()
        .find_map(|c| if let Cmd::Absolve { jobs, .. } = c { Some(jobs.clone()) } else { None })
        .expect("jobs");
    let outcomes = jobs
        .into_iter()
        .enumerate()
        .map(|(n, job)| Outcome {
            result: if n < successes {
                Ok(Copied { details_kept: n == 0 })
            } else {
                Err(CopyError::Mismatch)
            },
            job,
        })
        .take(successes + failures)
        .collect();
    send(scene, Msg::Absolved(outcomes));
}

#[then(expr = "the summary shows {int} copied and {int} failed")]
fn summary(scene: &mut Scene, copied: usize, failed: usize) {
    let Screen::Finished(finished) = &scene.model.screen else { panic!("not finished") };
    let summary = finished.summary();
    assert_eq!((summary.copied, summary.failed), (copied, failed), "the summary of the copy");
    assert!(
        finished.actions.iter().any(|a| matches!(a, Action::Copy(_))),
        "the finished work kept its copies"
    );
}

#[given(expr = "a finished scan with {int} higher-quality Takeout copies")]
fn richer_finished(scene: &mut Scene, count: u8) {
    folders_chosen(scene, "/photos".into(), "/takeout".into());
    start_scan(scene);
    send(scene, Msg::ScanEnded(ScanEnd::Done(Box::new(richer_scan(count)))));
}

#[when("I import all the higher-quality copies")]
fn import_richer(scene: &mut Scene) {
    send(scene, Msg::ImportAllRicher);
}

#[then(expr = "{int} higher-quality copies are waiting for a decision")]
fn richer_waiting(scene: &mut Scene, count: usize) {
    assert_eq!(findings(scene).richer_pending(), count, "higher-quality copies waiting");
}

#[then("a preview of the selected Takeout photo is requested")]
fn preview_requested(scene: &mut Scene) {
    let selected = findings(scene).selected.clone();
    let asked = scene
        .commands
        .iter()
        .any(|c| matches!(c, Cmd::LoadPreview { path, .. } if Some(path) == selected.as_ref()));
    assert!(asked, "a preview was asked for");
}

#[when(expr = "the preview of the selected photo arrives with {int} bytes")]
fn preview_arrives(scene: &mut Scene, size: usize) {
    let path = findings(scene).selected.clone().expect("selection");
    send(scene, Msg::PreviewReady(path, Some(vec![0u8; size].into())));
}

#[then("the selected photo has its preview ready")]
fn preview_ready(scene: &mut Scene) {
    let findings = findings(scene);
    let path = findings.selected.clone().expect("selection");
    assert!(
        matches!(&findings.looks.preview, original_sin::model::Preview::Ready(of, _) if *of == path),
        "the preview shown is of the selected photo"
    );
}

#[when("I browse for a Takeout zip")]
fn browse_zip(scene: &mut Scene) {
    send(scene, Msg::BrowseZip);
}

#[then("a zip picker is opened")]
fn zip_picker(scene: &mut Scene) {
    assert!(scene.commands.iter().any(|c| matches!(c, Cmd::PickZip)), "a zip is asked for");
}

#[then(expr = "the summary says {int} photos had their details kept beside them")]
fn details_kept(scene: &mut Scene, count: usize) {
    let Screen::Finished(finished) = &scene.model.screen else { panic!("not finished") };
    assert_eq!(finished.summary().details_kept, count, "photos with details beside them");
}

fn main() {
    futures::executor::block_on(Scene::cucumber().fail_on_skipped().run_and_exit("features"));
}
