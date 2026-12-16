//! Splitting scans of prints, from the Tools menu.

use egui_kittest::kittest::Queryable;

use super::{harness, library_app};
use crate::app::library as lib;

#[test]
fn the_chosen_scan_is_split_from_the_tools_menu() {
    let mut app = library_app();
    let photo = app.library.catalog.find(std::path::Path::new("a.jpg")).expect("a photo");
    app.library.selected = [photo].into();
    let mut harness = harness(app);
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label("Split scanned prints").click();
    harness.run();
    let sent = &harness.state().sent;
    let split = sent.iter().find_map(|command| match command {
        crate::app::Cmd::Library(lib::Cmd::Split(splitting)) => Some(splitting),
        _ => None,
    });
    assert_eq!(split.map(|splitting| splitting.items.len()), Some(1));
}
