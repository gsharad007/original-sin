//! The pages shown instead of the photos while the library is not open.

use super::*;
use crate::app::library::load;
use crate::app::tasks;

#[test]
fn opening_failed_and_closed_libraries_explain_themselves() {
    let mut app = App::default();
    app.library.status = Status::Opening;
    app.library.tasks.start(Kind::Open, 4);
    app.library.tasks.progress(Kind::Open, 2, 4);
    let mut harness = harness(app);
    harness.get_by_label("Opening your library");
    harness.get_by_label("2 of 4 files");
    assert!(harness.query_by_label("Reading the library").is_none(), "shown once, not twice");
    harness.state_mut().app.library.status = Status::Failed("gone".into());
    harness.run();
    harness.get_by_label("Try again").click();
    harness.run();
    harness.state_mut().app.library.status = Status::Closed;
    harness.run();
    harness.get_by_label("Choose library folder\u{2026}");
}

#[test]
fn reading_the_library_can_be_stopped_to_choose_another_folder() {
    let mut app = App::default();
    drop(app.step(load::Msg::Open("/whole/drive".into()).into()));
    let mut harness = harness(app);
    harness.get_by_label("Stop").click();
    harness.run_steps(3);
    let stop = |command: &crate::app::Cmd| {
        matches!(command, crate::app::Cmd::Library(lib::Cmd::Stop(Kind::Open)))
    };
    assert!(asked_for(&harness, stop));
    harness.get_by_label("Stopping\u{2026}");
    let stopped = Box::new(Err(load::STOPPED.to_owned()));
    drop(harness.state_mut().app.step(load::Msg::Done("/whole/drive".into(), stopped).into()));
    harness.run();
    harness.get_by_label("Reading the library was stopped.");
    harness.get_by_label("Try again");
    harness.get_by_label("Choose another folder\u{2026}");
}

#[test]
fn a_model_being_downloaded_is_told_in_megabytes() {
    let mut app = idle_app();
    app.library.tasks.finish(Kind::Save);
    app.library.tasks.start(Kind::Learn, 20_000);
    drop(app.step(tasks::Msg::Fetching(Kind::Learn, 12, 607).into()));
    let harness = harness(app);
    harness.get_by_label("Downloading the model");
    harness.get_by_label("12 of 607 MB");
    harness.get_by_label("Stop");
}

#[test]
fn work_not_yet_counted_gives_no_count() {
    let mut app = idle_app();
    app.library.tasks.finish(Kind::Save);
    app.library.tasks.start(Kind::Export, 0);
    let mut harness = harness(app);
    let counts = |harness: &Harness<'static, State>| {
        let words = drawn::words(harness).into_iter().map(|(word, _)| word);
        words.filter(|word| word.contains(" of ")).collect::<Vec<_>>()
    };
    assert_eq!(counts(&harness), Vec::<String>::new());
    harness.state_mut().app.library.tasks.progress(Kind::Export, 1, 3);
    harness.run_steps(2);
    assert_eq!(counts(&harness).len(), 1, "{:?}", counts(&harness));
}
