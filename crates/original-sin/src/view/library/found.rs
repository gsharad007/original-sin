//! What the finder offers beside the commands: each album to join and
//! preset to give, and what the collection on show allows.

use sin_catalog::Collection;

use super::copies;
use crate::app::Msg;
use crate::app::library::naming::What;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::{
    Field, Library, backup, codes, edit, family, judging, naming, relatives,
};

/// A name, and what does it.
type Found = (String, Vec<Msg>);

fn does(name: impl Into<String>, msg: impl Into<Msg>) -> Found {
    (name.into(), vec![msg.into()])
}

pub(crate) fn all(library: &Library) -> Vec<Found> {
    let kept = [
        does("Short codes\u{2026}", codes::Msg::Ask),
        does("Back up now", backup::Msg::Run { deep: false }),
        does("Back up to another folder\u{2026}", backup::Msg::Choose),
    ];
    joining(library).into_iter().chain(here(library)).chain(kept).collect()
}

/// Each album to put photos in, and each preset to give them.
fn joining(library: &Library) -> Vec<Found> {
    let album = |name: &str| {
        let draft = edit::Msg::Draft(Field::Album, name.to_owned());
        let msgs = [draft, edit::Msg::Commit(Field::Album)].map(Msg::from).into();
        (format!("Add to {name}"), msgs)
    };
    let preset = |(at, name)| does(format!("Give the look {name}"), Retouch::ApplyPreset(at));
    let presets = library.retouch.presets.iter().map(|kept| &kept.name).enumerate();
    library.catalog.albums.names().map(album).chain(presets.map(preset)).collect()
}

/// What a right click on the collection on show offers.
fn here(library: &Library) -> Vec<Found> {
    match &library.collection {
        Collection::Album(name) => album(library, name),
        Collection::Person(name) => person(name),
        Collection::Search(name) => search(name),
        Collection::Duplicates => copies::choices().map(|(name, msg)| does(name, msg)).collect(),
        Collection::Bursts => vec![does("Keep the best of each burst", judging::Msg::KeepBest)],
        _ => Vec::new(),
    }
}

fn search(name: &str) -> Vec<Found> {
    vec![does("Forget this search", edit::Msg::ForgetSearch(name.to_owned()))]
}

fn person(name: &str) -> Vec<Found> {
    let rename = naming::Msg::Ask(What::Person(name.to_owned()));
    let relatives = relatives::Msg::Ask(name.to_owned());
    vec![does("Rename\u{2026}", rename), does("Birthday and family\u{2026}", relatives)]
}

fn album(library: &Library, name: &str) -> Vec<Found> {
    let share = does("Share this album\u{2026}", family::Msg::Open(name.to_owned()));
    let stop = || does("Stop keeping this album shared", family::Msg::Stop(name.to_owned()));
    let stop = library.shares.get(name).map(|_| stop());
    let delete = does("Delete this album", edit::Msg::DeleteAlbum(name.to_owned()));
    [Some(share), stop, Some(delete)].into_iter().flatten().collect()
}
