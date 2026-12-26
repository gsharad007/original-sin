//! Albums made and deleted, and what becomes of their being shared.

use super::*;
use crate::app::library::edit::{Field, Msg as Edit};

fn shared_trip() -> Library {
    let mut library = with_trip();
    library.shares.set("Trip", Share::new(ann(), true));
    library
}

fn join(library: &mut Library, album: &str) -> Vec<Cmd> {
    drop(library.edit(Edit::Draft(Field::Album, album.into())));
    library.edit(Edit::Commit(Field::Album))
}

#[test]
fn a_deleted_album_is_no_longer_shared_until_that_is_undone() {
    let mut library = shared_trip();
    let commands = library.edit(Edit::DeleteAlbum("Trip".into()));
    let [Cmd::SaveAlbums { .. }, Cmd::SaveShares { shares, .. }] = &commands[..] else {
        panic!("{commands:?}")
    };
    assert!(shares.is_empty());
    assert!(library.notice.as_deref().is_some_and(|said| said.contains("stays shared as it is")));
    drop(library.edit(Edit::Undo));
    assert_eq!(library.shares.get("Trip").map(|share| &share.people), Some(&ann()));
    drop(library.edit(Edit::Redo));
    assert!(library.shares.is_empty());
}

#[test]
fn a_new_album_is_not_shared_with_those_an_old_one_of_its_name_was() {
    let mut library = with_trip();
    library.shares.set("Party", Share::new(ann(), true));
    drop(join(&mut library, "Party"));
    assert!(library.shares.is_empty(), "left by an album deleted before");
    library.shares.set("Trip", Share::new(ann(), true));
    drop(join(&mut library, "Trip"));
    assert!(library.shares.get("Trip").is_some(), "more photos in the same album");
}
