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

/// The backup of a library with a folder added to it that holds one photo,
/// in one album, and a new folder to bring it back to.
struct Lost {
    _top: tempfile::TempDir,
    route: Route,
    added: PathBuf,
}

fn lost() -> Lost {
    let top = tempfile::tempdir().expect("temp");
    let [backup, library, added] = ["backup", "library", "added"].map(|name| top.path().join(name));
    for folder in [&backup, &library, &added] {
        fs::create_dir_all(folder).expect("folder");
    }
    sin_library::folders::add(&backup, &added).expect("listed");
    let place = sin_backup::place_of(&backup, &added);
    fs::create_dir_all(&place).expect("folder");
    fs::write(place.join("a.jpg"), b"a").expect("photo");
    let mut albums = sin_catalog::Albums::default();
    assert!(albums.add("Trip", [added.join("a.jpg").as_path()]));
    sin_library::save_albums(&backup, &albums).expect("albums");
    Lost { _top: top, route: Route { backup, library }, added }
}

/// Compares the two, then brings back all that is missing.
fn bring_all(route: &Route, told: &(Post, Inbox)) -> Summary {
    let look = Look { route: route.clone(), deep: true };
    let Msg::Compared(_, Ok(Some(found))) = answer(Cmd::Compare(look), told) else {
        panic!("compared")
    };
    assert_eq!((found.missing.files.len(), found.known), (3, true));
    let order = Order { missing: found.missing.files, ..Order::default() };
    let command = Cmd::BringBack { route: route.clone(), order };
    let Msg::Done(report) = answer(command, told) else { panic!("done") };
    report.result.expect("brought back")
}

#[test]
fn a_backup_with_an_added_folder_is_compared_and_brought_back() {
    let Lost { _top, route, added } = lost();
    assert_eq!(bring_all(&route, &post()).added, 3);
    assert_eq!(fs::read(added.join("a.jpg")).expect("home"), b"a");
    let albums = sin_library::load_albums(&route.library);
    assert_eq!(albums.members("Trip").len(), 1, "where it was");
    assert!(albums.contains("Trip", &added.join("a.jpg")));
    assert_eq!(added_to(&route.library), [added]);
}

#[test]
fn photos_of_a_disk_that_died_stay_in_their_albums() {
    let Lost { _top, route, added } = lost();
    fs::remove_dir(&added).expect("its disk died");
    let summary = bring_all(&route, &post());
    assert_eq!((summary.added, summary.failed), (3, Vec::new()));
    let place = sin_backup::place_of(Path::new(""), &added).join("a.jpg");
    assert_eq!(fs::read(route.library.join(&place)).expect("in the library"), b"a");
    let albums = || sin_library::load_albums(&route.library).members("Trip");
    assert_eq!(albums(), [place.as_path()]);
    let replacing = vec![PathBuf::from(".original-sin/albums.json")];
    let order = Order { replacing, ..Order::default() };
    let again = Cmd::BringBack { route: route.clone(), order };
    let Msg::Done(report) = answer(again, &post()) else { panic!("done") };
    assert_eq!(report.result.expect("brought back").replaced, 1);
    assert_eq!(albums(), [place], "also when only the albums are brought back later");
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
