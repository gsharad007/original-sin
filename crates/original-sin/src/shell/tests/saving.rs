//! Saves and readings of a library in turn.

use super::*;

/// A folder with 300 photos, and a shell that was just told to keep each
/// as a favourite.
fn saving() -> (tempfile::TempDir, Shell) {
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
    let write = library::Cmd::Write { root, items };
    shell.run(Cmd::Library(write), &egui::Context::default());
    (folder, shell)
}

#[test]
fn a_library_is_read_once_what_was_said_before_is_on_disk() {
    let (folder, mut shell) = saving();
    let open = library::Cmd::Open { root: folder.path().into() };
    shell.run(Cmd::Library(open), &egui::Context::default());
    let found = hear(&shell.inbox, |msg| match msg {
        library::Msg::Load(library::load::Msg::Done(_, found)) => Some(*found),
        _ => None,
    });
    let catalog = found.expect("read").opened.catalog;
    assert_eq!(catalog.len(), 300);
    assert!(catalog.entries().iter().all(|entry| entry.meta.favorite));
}

#[test]
fn a_backup_has_all_that_was_said_before_it_began() {
    let (folder, mut shell) = saving();
    let disk = tempfile::tempdir().expect("temp");
    let (root, to) = (folder.path().to_path_buf(), disk.path().to_path_buf());
    let backup = library::Cmd::Backup { root, to, deep: false };
    shell.run(Cmd::Library(backup), &egui::Context::default());
    let report = hear(&shell.inbox, |msg| match msg {
        library::Msg::Backup(library::backup::Msg::Done(report)) => Some(report),
        _ => None,
    });
    assert_eq!(report.result.expect("backed up").added, 600, "each photo and what is said of it");
}
