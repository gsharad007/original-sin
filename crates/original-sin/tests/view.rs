#![allow(clippy::expect_used)]

mod common;

use eframe::egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use original_sin::model::{Model, Msg, ScanEnd, Screen, Side};
use original_sin::view::view;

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
    harness.get_by_label("Google Takeout");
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
