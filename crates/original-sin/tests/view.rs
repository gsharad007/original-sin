//! What the merge's screens show, drawn headless.
#![allow(clippy::expect_used, reason = "a test stops at the first broken expectation")]

mod common;

use eframe::egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use original_sin::model::{Finished, Model, Msg, ScanEnd, ScanRequest, Screen, Side};
use original_sin::view::view;
use sin_core::{Action, ContentHash, CopyJob, Layout};
use sin_engine::{Copied, CopyError, Outcome, Thoroughness};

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

fn settle(harness: &mut Harness<'static, Model>) {
    let selected = match &harness.state().screen {
        Screen::Findings(findings) => findings.selected.clone(),
        _ => None,
    };
    if let Some(path) = selected {
        drop(harness.state_mut().step(Msg::PreviewReady(path, None)));
    }
}

fn chosen() -> Model {
    let mut model = Model::default();
    drop(model.step(Msg::Picked(Side::Library, "/photos".into())));
    drop(model.step(Msg::Picked(Side::Takeout, "/takeout".into())));
    model
}

fn judged(import: u8, covered: u8, doubtful: u8) -> Model {
    let mut model = chosen();
    drop(model.step(Msg::StartScan));
    drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(common::scan_with(
        import, covered, doubtful,
    ))))));
    model
}

#[test]
fn setup_offers_both_folders_and_a_disabled_scan() {
    let harness = harness(Model::default());
    harness.get_by_label("Your library");
    harness.get_by_label("Import from");
    assert!(harness.get_by_label("Scan").accesskit_node().is_disabled());
}

#[test]
fn scan_button_starts_scanning_once_both_folders_are_chosen() {
    let mut harness = harness(chosen());
    harness.get_by_label("Scan").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().screen, Screen::Scanning(_)));
}

#[test]
fn findings_summarise_the_scan_with_text_not_only_colour() {
    let harness = harness(judged(3, 2, 2));
    harness.get_by_label("need your call");
    harness.get_by_label("to import");
    harness.get_by_label("already in your library");
}

#[test]
fn the_k_key_keeps_the_original_in_the_confession_booth() {
    let mut harness = harness(judged(0, 0, 2));
    harness.get_by_label("need your call").click();
    harness.run_steps(2);
    settle(&mut harness);
    harness.run();
    harness.get_by_label("Keep my original (K)");
    harness.key_press(Key::K);
    harness.run_steps(2);
    settle(&mut harness);
    harness.run();
    let Screen::Findings(findings) = &harness.state().screen else { panic!("findings expected") };
    assert_eq!(findings.tally.undecided, 1);
}

#[test]
fn absolving_asks_for_confirmation_before_copying() {
    let mut harness = harness(judged(3, 0, 0));
    harness.get_by_label("Absolve").click();
    harness.run();
    harness.get_by_label_contains("Copy 3 photos into /photos?");
    harness.get_by_label("Yes, copy").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().screen, Screen::Absolving(_)));
}

#[test]
fn setup_offers_a_zip_picker_for_the_takeout() {
    let harness = harness(Model::default());
    harness.get_by_label("Zip file...");
}

#[test]
fn a_higher_quality_takeout_copy_is_flagged_and_can_be_imported_in_bulk() {
    let mut model = chosen();
    drop(model.step(Msg::StartScan));
    drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(common::richer_scan(2))))));
    let mut harness = harness(model);
    harness.get_by_label("need your call").click();
    harness.run_steps(2);
    settle(&mut harness);
    harness.run();
    harness.get_by_label("Higher quality than your original");
    harness.get_by_label("Import the higher-quality Takeout copies (2)").click();
    harness.run_steps(2);
    settle(&mut harness);
    harness.run();
    let Screen::Findings(findings) = &harness.state().screen else { panic!("findings expected") };
    assert_eq!(findings.tally.undecided, 0);
    assert_eq!(findings.tally.copies, 2);
}

fn job(name: &str) -> CopyJob {
    CopyJob {
        from: format!("t/{name}").into(),
        to: format!("2024/{name}").into(),
        stamp: None,
        taken: None,
        content: ContentHash::from_bytes([1; 32]),
        bytes: 1000,
        place: None,
        caption: None,
    }
}

fn copied(name: &str, restored: bool) -> Outcome {
    Outcome { job: job(name), result: Ok(Copied { metadata_restored: restored }) }
}

fn failed(name: &str, reason: &str) -> Outcome {
    Outcome { job: job(name), result: Err(CopyError::Io(std::io::Error::other(reason.to_owned()))) }
}

fn done(planned: usize, outcomes: Vec<Outcome>) -> Model {
    let request = ScanRequest {
        library: "/photos".into(),
        takeout: "/takeout".into(),
        layout: Layout::YearDay,
        depth: Thoroughness::Quick,
    };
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
    harness.get_by_label("Absolved.");
    harness.get_by_label_contains("2 photos copied");
    assert!(harness.query_by_label_contains("failed").is_none());
    assert!(harness.query_by_label_contains("cancelled").is_none());
}

#[test]
fn restored_metadata_is_reported() {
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
    harness.get_by_label_contains("2 photos not copied because the run was cancelled");
}

#[test]
fn the_finished_screen_offers_to_open_export_and_restart() {
    let mut harness = logging(done(1, vec![copied("a.jpg", false)]));
    harness.get_by_label("Open library folder").click();
    harness.run_steps(2);
    harness.get_by_label("Export CSV report").click();
    harness.run_steps(2);
    assert_eq!(harness.state().1, ["OpenLibrary", "ExportReport"]);
    harness.get_by_label("Scan again").click();
    harness.run_steps(2);
    assert!(matches!(harness.state().0.screen, Screen::Setup(_)));
}
