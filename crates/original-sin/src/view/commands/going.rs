//! Getting about: the window's pages, its panels and its lists.

use super::{Command, Does, Title, Way, does, here, say};
use crate::app::library::{Library, Section, browse, looks};
use crate::app::{Msg, Tab, palette};
use sin_catalog::Collection;

pub(super) const EVERYWHERE: [Command; 3] = [
    does(("go.next-panel", "Go to the next panel"), &["Tab", "F6"], Does::Go(Way::Panel(1))),
    does(
        ("go.last-panel", "Go to the panel before"),
        &["Shift+Tab", "Shift+F6"],
        Does::Go(Way::Panel(-1)),
    ),
    does(("go.letters", "Letters to type for a click"), &[";", "Ctrl+;"], Does::Go(Way::Letters)),
];

pub(super) const WINDOW: [Command; 3] = [
    say(("app.finder", "Do or find anything"), &["Ctrl+K"], |_| palette::Msg::Open.into()),
    say(("app.keys", "Show every key"), &["?", "F1"], |_| Msg::Keys(true)),
    here(("app.search", "Search"), &["/", "Ctrl+F"]),
];

pub(super) const TABS: [Command; 3] = [
    say(("go.library", "Go to the library"), &["Ctrl+1", "G B"], |_| Msg::Tab(Tab::Library)),
    say(("go.import", "Import photos"), &["Ctrl+2", "G I"], |_| Msg::Tab(Tab::Import)),
    say(("go.map", "Go to the map"), &["Ctrl+3", "G M"], |_| Msg::Tab(Tab::Map)),
];

const fn list(title: Title, keys: super::Keys, tab: Section) -> Command {
    does(title, keys, Does::List(tab)).line(tab.name())
}

pub(super) const LISTS: [Command; 14] = [
    say(("go.all", "Show all photos"), &["G G"], |_| show(Collection::All)).line("All photos"),
    say(("go.favourites", "Show favourites"), &["G H"], |_| show(Collection::Favorites))
        .line("Favourites"),
    list(("go.timeline", "List: Timeline"), &["G D"], Section::Timeline),
    list(("go.albums", "List: Albums"), &["G A"], Section::Albums),
    list(("go.folders", "List: Folders"), &["G F"], Section::Folders),
    list(("go.tags", "List: Tags"), &["G T"], Section::Tags),
    list(("go.people", "List: People"), &["G W"], Section::People),
    list(("go.faces", "List: Faces"), &["G U"], Section::Faces),
    list(("go.places", "List: Places"), &["G P"], Section::Places),
    list(("go.trips", "List: Trips"), &["G R"], Section::Trips),
    list(("go.events", "List: Events"), &["G E"], Section::Events),
    list(("go.things", "List: Things"), &["G N"], Section::Things),
    list(("go.cameras", "List: Cameras"), &["G C"], Section::Cameras),
    list(("go.searches", "List: Searches"), &["G S"], Section::Searches),
];

fn show(collection: Collection) -> Msg {
    browse::Msg::Show(collection).into()
}

/// This tab of the collections, their panel shown if it is hidden.
pub(super) fn listing(library: &Library, tab: Section) -> Vec<Msg> {
    let shown = (!library.looks.collections).then_some(looks::Msg::Collections);
    shown.into_iter().chain([looks::Msg::Section(tab)]).map(Msg::from).collect()
}

pub(super) const MAP: [Command; 8] = [
    here(("map.left", "Move the map left"), &["Left"]).line("Move"),
    here(("map.right", "Move the map right"), &["Right"]).line("Move"),
    here(("map.up", "Move the map up"), &["Up"]).line("Move"),
    here(("map.down", "Move the map down"), &["Down"]).line("Move"),
    here(("map.nearer", "Zoom the map in"), &["+", "="]).line("Nearer, further"),
    here(("map.further", "Zoom the map out"), &["-"]).line("Nearer, further"),
    here(("map.fit", "Fit all photos on the map"), &["0"]).line("Fit all photos"),
    here(("map.show", "Show the photos nearest the middle"), &["Enter"])
        .line("Photos in the middle"),
];

pub(super) const REVIEW: [Command; 5] = [
    here(("review.next", "Pick the next file"), &["N"]).line("Pick the next, the one before"),
    here(("review.previous", "Pick the file before"), &["P"]).line("Pick the next, the one before"),
    here(("review.keep", "Keep mine"), &["K"]),
    here(("review.import", "Import the new one"), &["I"]),
    here(("review.later", "Decide later"), &["Right"]),
];
