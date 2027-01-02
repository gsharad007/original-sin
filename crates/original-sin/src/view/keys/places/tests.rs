use super::*;
use crate::app::library::naming::{Naming, What};
use crate::app::library::organise::Renaming;
use crate::app::library::remake::Remaking;
use crate::app::library::testing::library;
use crate::app::library::{picks, relatives, sorting};

/// Every dialog of the library, as it is opened.
const DIALOGS: [fn(&mut Library); 12] = [
    |library| library.printing.open = true,
    |library| library.collaging.open = true,
    |library| library.slideshowing.open = true,
    |library| library.sorting = Some(sorting::Sorting::default()),
    |library| {
        let what = What::Album("Sea".into());
        library.naming = Some(Naming { what, typed: String::new() });
    },
    |library| {
        let (name, typed) = ("Ann".into(), sin_catalog::Relatives::default());
        library.relating = Some(relatives::Relating { name, typed });
    },
    |library| library.codes.typing = Some(String::new()),
    |library| library.picking = Some(picks::Picking::default()),
    |library| library.growing.person = Some("Ann".into()),
    |library| library.sharing.album = Some("Sea".into()),
    |library| {
        let (names, problem) = (vec![], None);
        let renaming = Renaming { photos: vec![0], template: String::new(), names, problem };
        library.organising.renaming = Some(renaming);
    },
    |library| {
        let ready = Err(String::new());
        library.remaking = Some(Remaking { file: None, told: None, music: None, ready });
    },
];

#[test]
fn a_dialog_takes_every_key_from_the_moment_it_opens() {
    let mut app = App { tab: Tab::Library, library: library(&["a.jpg"]), ..App::default() };
    let undrawn = Context::default();
    assert!(places(&app, &undrawn).contains(&Place::Grid));
    for (at, open) in DIALOGS.into_iter().enumerate() {
        app.library = library(&["a.jpg"]);
        open(&mut app.library);
        assert_eq!(places(&app, &undrawn), [], "dialog {at}, before it is drawn");
    }
}
