use std::fs;

use super::*;
use crate::app::Msg as AppMsg;
use crate::shell::tests::{Inbox, post, wait_for};

/// Runs one command and gives the first answer.
fn answer(command: Cmd, (post, inbox): &(Post, Inbox)) -> Msg {
    let writer = Writer::start(post.clone());
    run(command, post.clone(), (&mut Cancel::default(), &writer));
    wait_for(inbox, |msg| match msg {
        AppMsg::Restore(msg) => Some(msg),
        _ => None,
    })
}

#[test]
fn a_backup_with_an_added_folder_is_compared_and_brought_back() {
    let top = tempfile::tempdir().expect("temp");
    let [backup, library, added] = ["backup", "library", "added"].map(|name| top.path().join(name));
    for folder in [&backup, &library, &added] {
        fs::create_dir_all(folder).expect("folder");
    }
    sin_library::folders::add(&backup, &added).expect("listed");
    let place = sin_backup::place_of(&backup, &added);
    fs::create_dir_all(&place).expect("folder");
    fs::write(place.join("a.jpg"), b"a").expect("photo");
    let route = Route { backup, library: library.clone() };
    let told = post();
    let look = Look { route: route.clone(), deep: true };
    let Msg::Compared(_, Ok(Some(found))) = answer(Cmd::Compare(look), &told) else {
        panic!("compared")
    };
    assert_eq!((found.missing.files.len(), found.known), (2, true));
    let files = found.missing.files;
    let Msg::Done(report) = answer(Cmd::BringBack { route, files }, &told) else { panic!("done") };
    assert_eq!(report.result.expect("brought back").added, 2);
    assert_eq!(fs::read(added.join("a.jpg")).expect("home"), b"a");
    assert_eq!(added_to(&library), [added]);
}

fn added_to(library: &Path) -> Vec<PathBuf> {
    super::added(library)
}

#[test]
fn stopping_reaches_the_work_last_started() {
    let mut stop = Cancel::default();
    let (post, _inbox) = post();
    let writer = Writer::start(post.clone());
    let given = renewed(&mut stop);
    run(Cmd::Stop, post, (&mut stop, &writer));
    assert!(given.is_requested());
}
