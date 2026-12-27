//! Saves and readings of a library in turn.

use std::path::Path;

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
    let open = library::Cmd::Open { root: folder.path().into(), again: false };
    shell.run(Cmd::Library(open), &egui::Context::default());
    let found = hear(&shell.inbox, |msg| match msg {
        library::Msg::Load(library::load::Msg::Done(_, found)) => Some(*found),
        _ => None,
    });
    let catalog = found.expect("read").opened.catalog;
    assert_eq!(catalog.len(), 300);
    assert!(catalog.entries().iter().all(|entry| entry.meta.favorite));
}

/// Backs the folder up, and what came of it.
fn backed_up(folder: &tempfile::TempDir, shell: &mut Shell) -> sin_backup::Summary {
    let disk = tempfile::tempdir().expect("temp");
    let (root, to) = (folder.path().to_path_buf(), disk.path().to_path_buf());
    let backup = library::Cmd::Backup { root, to, deep: false };
    shell.run(Cmd::Library(backup), &egui::Context::default());
    let report = hear(&shell.inbox, |msg| match msg {
        library::Msg::Backup(library::backup::Msg::Done(report)) => Some(report),
        _ => None,
    });
    report.result.expect("backed up")
}

#[test]
fn a_backup_has_all_that_was_said_before_it_began() {
    let (folder, mut shell) = saving();
    let summary = backed_up(&folder, &mut shell);
    assert_eq!(summary.added, 600, "each photo and what is said of it");
    assert_eq!(summary.failed, []);
}

#[test]
fn a_backup_says_what_it_lacks_as_it_could_not_be_saved() {
    let (folder, mut shell) = saving();
    let (sidecar, photo) = (folder.path().join("late.jpg.xmp"), folder.path().join("late.jpg"));
    std::fs::write(&photo, "late").expect("a photo");
    std::fs::create_dir(&sidecar).expect("in the way");
    let meta = sin_catalog::Meta { favorite: true, ..Default::default() };
    let items = vec![("late.jpg".into(), 0, meta)];
    let write = library::Cmd::Write { root: folder.path().into(), items };
    shell.run(Cmd::Library(write), &egui::Context::default());
    let lacking = backed_up(&folder, &mut shell).failed;
    assert!(
        matches!(&lacking[..], [(at, why)] if at.ends_with("late.jpg") && why.contains("saved"))
    );
    std::fs::remove_dir(&sidecar).expect("out of the way");
    assert_eq!(backed_up(&folder, &mut shell).failed, []);
    assert!(sidecar.is_file());
}

/// What the shell tells of these files of the library.
fn retold(shell: &mut Shell, root: &Path, files: Vec<PathBuf>) -> sin_library::Retold {
    let retell = library::Cmd::Retell { root: root.into(), files };
    shell.run(Cmd::Library(retell), &egui::Context::default());
    hear(&shell.inbox, |msg| match msg {
        library::Msg::Folders(library::folders::Msg::Retold(_, _, told)) => Some(*told),
        _ => None,
    })
}

#[test]
fn what_sidecars_say_is_read_once_what_was_said_before_is_on_disk() {
    let (folder, mut shell) = saving();
    let sidecar = folder.path().join("299.jpg.xmp");
    let told = retold(&mut shell, folder.path(), vec![sidecar]);
    let [(photo, 0, meta)] = &told.photos[..] else { panic!("one photo: {told:?}") };
    assert!(photo == Path::new("299.jpg") && meta.favorite, "{told:?}");
}
