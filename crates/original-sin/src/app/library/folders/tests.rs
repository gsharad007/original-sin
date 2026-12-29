use super::*;
use crate::app::library::load::{self};
use crate::app::library::testing::{self, entry, library};
use crate::app::library::{organise, tools};

/// What reading `/lib` again finds: these photos, and these folders added.
fn read(library: &mut Library, names: &[&str], folders: &[&str]) -> Vec<Cmd> {
    let entries = names.iter().map(|name| entry(name, "2024:01:01 00:00:00")).collect();
    let folders = folders.iter().map(|folder| (PathBuf::from(folder), true)).collect();
    let found = testing::found(entries, folders);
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
    assert_eq!(added, [Cmd::Open { root: "/lib".into(), again: false }]);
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
    assert_eq!(library.folders(Msg::Noticed), [Cmd::Open { root: "/lib".into(), again: false }]);
    drop(read(&mut library, &["a.jpg", "b.jpg", "c.jpg"], &[]));
    assert_eq!(library.notice.as_deref(), Some("2 photos arrived in the library's folders."));
    for after in ["one left", "nothing changed since"] {
        drop(library.folders(Msg::Noticed));
        drop(read(&mut library, &["a.jpg", "b.jpg"], &[]));
        assert_eq!(
            library.notice.as_deref(),
            Some("1 photo left the library's folders."),
            "{after}"
        );
    }
}

#[test]
fn photos_noticed_while_busy_are_picked_up_after() {
    let mut library = library(&["a.jpg"]);
    drop(library.load(load::Msg::Reload));
    assert_eq!(library.folders(Msg::Noticed), [], "already reading");
    assert!(library.noticed);
    let commands = read(&mut library, &["a.jpg"], &[]);
    assert!(
        commands.contains(&Cmd::Open { root: "/lib".into(), again: false }),
        "read again at once"
    );
    assert!(!library.noticed && library.arriving == Some(1));
    let failed = library.on(load::Msg::Done("/lib".into(), Box::new(Err("gone".into()))).into());
    assert_eq!(failed, []);
    assert_eq!(library.arriving, None);
}

#[test]
fn a_folder_added_while_the_library_is_read_or_moved_about_is_read_after() {
    let open = Cmd::Open { root: "/lib".into(), again: false };
    let added = || Msg::Changed(Ok(vec!["/disk".into()]));
    let mut library = library(&["a.jpg"]);
    drop(library.load(load::Msg::Reload));
    assert_eq!(library.folders(added()), [], "already reading");
    assert!(read(&mut library, &["a.jpg"], &[]).contains(&open));
    drop(read(&mut library, &["a.jpg", "/disk/b.jpg"], &["/disk"]));
    assert!(library.tasks.start(Kind::Organise, 1));
    assert_eq!(library.folders(added()), [], "files are on their way");
    let organised = organise::Msg::Done(vec![("a.jpg".into(), Ok(()))]);
    assert!(library.on(organised.into()).contains(&open));
}

/// A library with a photo of its own and two on a disk that is away.
fn with_disk_away() -> Library {
    let mut library = testing::choosing(&["a.jpg", "/disk/b.jpg", "/disk/c.jpg"], &["/disk/b.jpg"]);
    library.folders = vec![("/disk".into(), false)];
    library
}

#[test]
fn a_disk_that_goes_and_comes_back_is_told_of_once() {
    let mut library = library(&["a.jpg"]);
    let mut reading = |here: bool| {
        library.notice = None;
        let found = testing::found(
            vec![entry("a.jpg", "2024:01:01 00:00:00")],
            vec![("/disk".into(), here)],
        );
        drop(library.on(load::Msg::Done("/lib".into(), Box::new(Ok(found))).into()));
        library.notice.take().unwrap_or_default()
    };
    assert_eq!(reading(true), "");
    assert!(reading(false).starts_with("/disk is not there"));
    assert_eq!(reading(false), "");
    assert_eq!(reading(true), "/disk is back.");
}

#[test]
fn files_on_a_disk_not_plugged_in_are_not_moved_or_binned_but_can_be_marked() {
    use crate::app::library::organise::Msg as Organise;
    let mut library = with_disk_away();
    for msg in [Organise::Trash, Organise::Rename] {
        assert_eq!(library.on(msg.into()), []);
        assert!(!library.organising.asking());
        let said = library.notice.take();
        assert_eq!(said.as_deref(), Some("1 photo is on a disk not plugged in, so left alone."));
    }
    let own = library.catalog.find(Path::new("a.jpg")).expect("own");
    library.selected.insert(own);
    assert_eq!(library.on(Organise::Trash.into()), []);
    assert_eq!(
        library.organising.ask.take().map(|ask| ask.question).as_deref(),
        Some("Move a.jpg to the trash?")
    );
    let rate = sin_catalog::Edit::Favorite(true);
    let commands = library.on(crate::app::library::edit::Msg::Apply(rate).into());
    let written = commands.iter().map(|command| match command {
        Cmd::Write { items, .. } => ("beside", items.len()),
        _ => ("else", 0),
    });
    assert_eq!(written.collect::<Vec<_>>(), [("beside", 2)]);
}

#[test]
fn screen_size_copies_are_made_once_asked_for() {
    let mut library = with_disk_away();
    let commands = library.on(load::Msg::KeepLarge(true).into());
    assert!(
        matches!(&commands[..], [Cmd::MakeThumbnails(making)] if making.large && making.photos.len() == 3)
    );
    let usage = sin_imaging::thumbs::Usage { files: 2, bytes: 9 };
    assert_eq!(library.on(load::Msg::Large(usage).into()), []);
    assert_eq!(library.large, Large { on: true, usage });
}
