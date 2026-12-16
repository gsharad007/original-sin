//! Printing: the dialog from the Tools menu or Ctrl+P, and what it sends.

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_library::print::{Layout, Paper, PrintOptions};

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::print::Destination;
use crate::app::library::{Cmd as LibraryCmd, Purpose};

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn opened() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let mut harness = harness(app);
    press(&mut harness, "Tools");
    press(&mut harness, "Print\u{2026} (Ctrl+P)");
    harness
}

fn sent_print(harness: &Harness<'static, State>) -> Option<(usize, PrintOptions, Destination)> {
    harness.state().sent.iter().find_map(|command| match command {
        Cmd::Library(LibraryCmd::Print(pages)) => {
            Some((pages.items.len(), pages.options, pages.to.clone()))
        }
        _ => None,
    })
}

#[test]
fn the_dialog_sets_paper_layout_and_cropping_then_prints() {
    let mut harness = opened();
    harness.get_by_label("Print 2 photos");
    harness.get_by_label("2 pages of A4. They open in your PDF viewer, which prints them.");
    press(&mut harness, "Letter");
    press(&mut harness, "Layout");
    press(&mut harness, "Four a page");
    press(&mut harness, "Crop photos to fill their spaces");
    press(&mut harness, "Print");
    let four = Layout::Grid { across: 2, down: 2 };
    let options = PrintOptions { paper: Paper::LETTER, layout: four, fill: true };
    assert_eq!(sent_print(&harness), Some((2, options, Destination::Printer)));
    assert!(!harness.state().app.library.printing.open);
}

#[test]
fn pages_can_be_saved_and_the_dialog_closed() {
    let mut harness = opened();
    press(&mut harness, "Save as PDF\u{2026}");
    let picked = &harness.state().sent;
    let pick =
        |command: &Cmd| matches!(command, Cmd::Library(LibraryCmd::PickFolder(Purpose::Pdf)));
    assert!(picked.iter().any(pick));
    let mut harness = opened();
    press(&mut harness, "Cancel");
    assert!(!harness.state().app.library.printing.open);
}

#[test]
fn ctrl_p_opens_the_dialog_and_enter_prints() {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let mut harness = harness(app);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::P);
    harness.run();
    assert!(harness.state().app.library.printing.open);
    harness.key_press(Key::Enter);
    harness.run();
    assert!(sent_print(&harness).is_some());
}

#[test]
fn ctrl_p_flags_nothing_even_when_ctrl_is_let_go_within_the_frame() {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let picked = app.library.overview.picked;
    let mut harness = harness(app);
    let modifiers = Modifiers::COMMAND;
    let key = |pressed| egui::Event::Key {
        key: Key::P,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    harness.event(key(true));
    harness.event(key(false));
    harness.run();
    let library = &harness.state().app.library;
    assert!(library.printing.open);
    assert_eq!(library.overview.picked, picked);
}
