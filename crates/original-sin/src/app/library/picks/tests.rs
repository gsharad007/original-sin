use sin_catalog::Collection;
use sin_catalog::picks::Mark;

use super::*;
use crate::app::library::testing::library;
use crate::app::library::{Field, edit};

/// What the page of a gallery of these photos makes of the first being
/// picked and the second remarked on.
fn sent(library: &Library) -> String {
    let marks: Vec<String> =
        library.catalog.entries().iter().map(|entry| Mark::of(entry).to_string()).collect();
    format!(
        "Picks from Rome\n0001 {} picked\n0002 {} remark: Too dark\n0003 9999999999 picked",
        marks[0], marks[1]
    )
}

fn notes(library: &Library) -> Vec<Option<&str>> {
    library.catalog.entries().iter().map(|entry| entry.meta.note.as_deref()).collect()
}

#[test]
fn picks_go_in_an_album_and_remarks_in_notes_as_one_step() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    let text = sent(&library);
    assert_eq!(library.pick(Msg::Ask), Vec::<Cmd>::new());
    drop(library.pick(Msg::Type(text)));
    let picking = library.picking.as_ref().expect("asked");
    let said = "1 photo for the album \u{201c}Rome picks\u{201d} \u{b7} 1 remarked on \u{b7} \
                1 not in this library";
    assert_eq!(picking.summary().as_deref(), Ok(said));
    assert_ne!(library.pick(Msg::Confirm), Vec::<Cmd>::new());
    assert_eq!(library.collection, Collection::Album("Rome picks".into()));
    assert_eq!(
        (library.shown.clone(), notes(&library)),
        (vec![0], vec![None, Some("Too dark"), None])
    );
    drop(library.edit(edit::Msg::Undo));
    assert_eq!((library.catalog.albums.names().count(), notes(&library)), (0, vec![None; 3]));
}

#[test]
fn a_remark_joins_the_note_there_is_once() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    drop(library.catalog.apply(&[1], &Edit::Note(Some("Print this".into()))));
    let text = sent(&library);
    for _ in 0..2 {
        for msg in [Msg::Ask, Msg::Type(text.clone()), Msg::Confirm] {
            drop(library.pick(msg));
        }
    }
    assert_eq!(notes(&library), [None, Some("Print this \u{b7} Too dark")]);
    library.focus = Some(1);
    library.sync_drafts();
    assert_eq!(library.draft(Field::Note), "Print this \u{b7} Too dark");
}

#[test]
fn text_with_no_picks_says_so_and_changes_nothing() {
    let mut library = library(&["a.jpg"]);
    for (text, said) in [
        ("", Ok(String::new())),
        ("Thank you!", Err("No picks in this.")),
        ("0001 9999999999 picked", Err("None of these photos are here.")),
    ] {
        drop(library.pick(Msg::Ask));
        drop(library.pick(Msg::Type(text.into())));
        assert_eq!(library.picking.as_ref().expect("asked").summary(), said);
        assert_eq!(library.pick(Msg::Confirm), Vec::<Cmd>::new());
    }
    assert!(library.picking.is_some() && !library.history.can_undo());
}
