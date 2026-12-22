//! Saves and readings of a library in turn.

use super::*;

#[test]
fn a_library_is_read_once_what_was_said_before_is_on_disk() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let meta = sin_catalog::Meta { favorite: true, ..Default::default() };
    let items: Vec<_> = (0..300)
        .map(|n| {
            let name = PathBuf::from(format!("{n}.jpg"));
            std::fs::write(root.join(&name), n.to_string()).expect("a photo");
            (name, 0, meta.clone())
        })
        .collect();
    let mut shell = shell();
    let ctx = egui::Context::default();
    shell.run(Cmd::Library(library::Cmd::Write { root: root.clone(), items }), &ctx);
    shell.run(Cmd::Library(library::Cmd::Open { root }), &ctx);
    let found = wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(library::Msg::Load(library::load::Msg::Done(_, found))) => Some(*found),
        _ => None,
    });
    let catalog = found.expect("read").opened.catalog;
    assert_eq!(catalog.len(), 300);
    assert!(catalog.entries().iter().all(|entry| entry.meta.favorite));
}
