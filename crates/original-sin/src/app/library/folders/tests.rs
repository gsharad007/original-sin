use sin_catalog::{Albums, Catalog};
use sin_library::Opened;

use super::*;
use crate::app::library::load::{self, Found};
use crate::app::library::testing::{entry, library};
use crate::app::library::tools;

/// What reading `/lib` again finds: these photos, and these folders added.
fn read(library: &mut Library, names: &[&str], folders: &[&str]) -> Vec<Cmd> {
    let entries = names.iter().map(|name| entry(name, "2024:01:01 00:00:00")).collect();
    let folders = folders.iter().map(|folder| (PathBuf::from(folder), true)).collect();
    let opened =
        Opened { catalog: Catalog::new(entries, Albums::default()), unreadable: vec![], folders };
    let found = Found {
        opened,
        gazetteer: None,
        faces: sin_library::faces::Faces::default(),
        things: sin_library::things::Things::default(),
        writing: sin_library::writing::Writing::default(),
        qualities: sin_library::quality::Qualities::default(),
        points: sin_library::points::Points::default(),
        merged: sin_library::conflicts::Merged::default(),
        shares: sin_catalog::Shares::default(),
    };
    library.on(load::Msg::Done("/lib".into(), Box::new(Ok(found))).into())
}

fn watches(commands: &[Cmd]) -> Option<&Vec<PathBuf>> {
    commands.iter().find_map(|command| match command {
        Cmd::Watch(folders) => Some(folders),
        _ => None,
    })
}

#[test]
fn a_folder_is_chosen_added_and_read_with_the_rest() {
    let mut library = library(&["a.jpg"]);
    assert_eq!(library.folders(Msg::Add), [Cmd::PickFolder(Purpose::AddFolder)]);
    let picked = library.on(tools::Msg::Picked(Purpose::AddFolder, "/disk".into()).into());
    assert_eq!(picked, [Cmd::AddFolder { root: "/lib".into(), folder: "/disk".into() }]);
    let added = library.folders(Msg::Changed(Ok(vec!["/disk".into()])));
    assert_eq!(added, [Cmd::Open { root: "/lib".into() }]);
    let commands = read(&mut library, &["a.jpg", "/disk/b.jpg"], &["/disk"]);
    let all = [PathBuf::from("/lib"), PathBuf::from("/disk")];
    assert_eq!(watches(&commands).map(Vec::as_slice), Some(&all[..]));
    assert_eq!(library.folders, [(PathBuf::from("/disk"), true)]);
    drop(library.load(load::Msg::Reload));
    assert_eq!(watches(&read(&mut library, &["a.jpg"], &["/disk"])), None, "already watched");
}

#[test]
fn a_folder_is_taken_out_or_says_why_not() {
    let mut library = library(&["a.jpg"]);
    let removed = library.folders(Msg::Remove("/disk".into()));
    assert_eq!(removed, [Cmd::RemoveFolder { root: "/lib".into(), folder: "/disk".into() }]);
    assert_eq!(library.folders(Msg::Changed(Err("it overlaps".into()))), []);
    assert_eq!(library.notice.as_deref(), Some("it overlaps"));
    let mut closed = Library::default();
    assert_eq!(closed.folders(Msg::Add), []);
    assert_eq!(closed.add_folder("/disk".into()), []);
}

#[test]
fn photos_that_come_and_go_are_read_and_counted() {
    let mut library = library(&["a.jpg"]);
    library.notice = None;
    assert_eq!(library.folders(Msg::Noticed), [Cmd::Open { root: "/lib".into() }]);
    drop(read(&mut library, &["a.jpg", "b.jpg", "c.jpg"], &[]));
    assert_eq!(library.notice.as_deref(), Some("2 photos arrived in the library's folders."));
    drop(library.folders(Msg::Noticed));
    drop(read(&mut library, &["a.jpg", "b.jpg"], &[]));
    assert_eq!(library.notice.as_deref(), Some("1 photo left the library's folders."));
    drop(library.folders(Msg::Noticed));
    drop(read(&mut library, &["a.jpg", "b.jpg"], &[]));
    assert_eq!(library.notice.as_deref(), Some("1 photo left the library's folders."), "as it was");
}

#[test]
fn photos_noticed_while_busy_are_picked_up_after() {
    let mut library = library(&["a.jpg"]);
    drop(library.load(load::Msg::Reload));
    assert_eq!(library.folders(Msg::Noticed), [], "already reading");
    assert!(library.noticed);
    let commands = read(&mut library, &["a.jpg"], &[]);
    assert!(commands.contains(&Cmd::Open { root: "/lib".into() }), "read again at once");
    assert!(!library.noticed && library.arriving == Some(1));
    let failed = library.on(load::Msg::Done("/lib".into(), Box::new(Err("gone".into()))).into());
    assert_eq!(failed, []);
    assert_eq!(library.arriving, None);
}
