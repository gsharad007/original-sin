//! Moving over the photos, and how they and the panels are shown.

use sin_catalog::SortKey;

use super::{Command, Does, Title, does, here, say};
use crate::app::Msg;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::{
    About, Library, THUMB_SIZES, Zoom, browse, faces, looks, sorting, viewer,
};

pub(super) const MOVES: [Command; 8] = [
    here(("move.left", "Move left"), &["Left"]).line("Move"),
    here(("move.right", "Move right"), &["Right"]).line("Move"),
    here(("move.up", "Move up"), &["Up"]).line("Move"),
    here(("move.down", "Move down"), &["Down"]).line("Move"),
    here(("move.page-up", "Move a page up"), &["PageUp"]).line("A page up, down"),
    here(("move.page-down", "Move a page down"), &["PageDown"]).line("A page up, down"),
    here(("move.first", "Move to the first photo"), &["Home"]).line("First, last"),
    here(("move.last", "Move to the last photo"), &["End"]).line("First, last"),
];

fn sized(library: &Library, by: f32) -> Msg {
    let size = (library.thumb_size * by).clamp(THUMB_SIZES.0, THUMB_SIZES.1);
    browse::Msg::ThumbSize(size).into()
}

pub(super) const GRID: [Command; 9] = [
    does(
        ("grid.open", "Open the photo"),
        &["Enter"],
        Does::Several(|library| {
            library.focus.map(|at| viewer::Msg::Open(at).into()).into_iter().collect()
        }),
    ),
    here(("grid.choose", "Choose one more, or let it go"), &["Space"]),
    say(("grid.all", "Choose all photos"), &["Ctrl+A"], |_| browse::Msg::SelectAll.into())
        .line("Choose all, none"),
    say(("grid.none", "Choose none"), &["Esc"], |_| browse::Msg::SelectNone.into())
        .line("Choose all, none"),
    say(("grid.sort", "Sort through photos one at a time"), &["S"], |_| sorting::Msg::Start.into())
        .line("Sort through"),
    say(("grid.highlights", "Highlights: only the best photos, or all"), &["H"], |library| {
        browse::Msg::Highlights(library.highlights.is_none()).into()
    })
    .line("Highlights"),
    say(("grid.larger", "Larger thumbnails"), &["+", "="], |library| sized(library, 1.25))
        .line("Larger, smaller"),
    say(("grid.smaller", "Smaller thumbnails"), &["-"], |library| sized(library, 0.8))
        .line("Larger, smaller"),
    say(("grid.whole", "Show whole photos, or fill the squares"), &[], |_| {
        looks::Msg::Whole.into()
    }),
];

fn order(key: SortKey) -> Msg {
    browse::Msg::SortBy(key).into()
}

pub(super) const ORDERS: [Command; 6] = [
    say(("order.date", "Order by date taken"), &["O D"], |_| order(SortKey::Date)),
    say(("order.name", "Order by name"), &["O N"], |_| order(SortKey::Name)),
    say(("order.rating", "Order by rating"), &["O R"], |_| order(SortKey::Rating)),
    say(("order.size", "Order by file size"), &["O S"], |_| order(SortKey::Size)),
    say(("order.folder", "Order by folder"), &["O F"], |_| order(SortKey::Folder)),
    say(("order.reverse", "Reverse the order"), &["O O"], |_| browse::Msg::Reverse.into()),
];

fn step(steps: isize) -> Msg {
    viewer::Msg::Step(steps).into()
}

pub(super) const VIEWER: [Command; 7] = [
    say(("photo.next", "Next photo"), &["Right", "PageDown"], |_| step(1)),
    say(("photo.previous", "Previous photo"), &["Left", "PageUp"], |_| step(-1)),
    say(("photo.first", "First photo"), &["Home"], |_| step(isize::MIN)).line("First, last"),
    say(("photo.last", "Last photo"), &["End"], |_| step(isize::MAX)).line("First, last"),
    say(("photo.close", "Back to all photos"), &["Esc"], |_| viewer::Msg::Close.into()),
    here(("photo.slideshow", "Slideshow"), &["Space"]),
    say(("photo.faces", "Show or hide the boxes round faces"), &["N"], |library| {
        faces::Msg::Boxes(!library.faces.boxes).into()
    })
    .line("Boxes round faces"),
];

fn zoomed(library: &Library) -> Msg {
    let near = library.viewer.as_ref().is_some_and(|view| view.zoom != Zoom::Fit);
    viewer::Msg::Zoom(if near { Zoom::Fit } else { Zoom::Scale(1.0) }).into()
}

pub(super) const ZOOM: [Command; 4] = [
    say(("photo.compare", "Compare with the next photo"), &["C"], |_| viewer::Msg::Compare.into())
        .line("Compare"),
    say(("zoom.full", "Full size, or the whole photo"), &["Z"], zoomed).line("Full size, or whole"),
    here(("zoom.nearer", "Zoom in"), &["+", "="]).line("Nearer, further"),
    here(("zoom.further", "Zoom out"), &["-"]).line("Nearer, further"),
];

/// The tab before or after, of the edits or of what is said of the photo.
fn beside(library: &Library, by: isize) -> Msg {
    let looks = library.looks;
    let editing = library.retouch.open && library.viewer.is_some();
    let about = looks::Msg::About(looks.about.beside(by));
    if editing { looks::Msg::Kit(looks.kit.beside(by)) } else { about }.into()
}

/// This tab of the info, in place of the edits if those are open.
fn telling(library: &Library, tab: About) -> Vec<Msg> {
    let edits = library.retouch.open.then(|| Retouch::Panel(false).into());
    let shown = (!library.looks.info).then(|| looks::Msg::Info.into());
    edits.into_iter().chain(shown).chain([looks::Msg::About(tab).into()]).collect()
}

const fn info(title: Title, said: fn(&Library) -> Vec<Msg>) -> Command {
    does(title, &[], Does::Several(said))
}

pub(super) const PANELS: [Command; 8] = [
    say(("panel.list", "Show or hide the collections"), &["B"], |_| looks::Msg::Collections.into())
        .line("Collections, info"),
    say(("panel.info", "Show or hide the info panel"), &["I"], |_| looks::Msg::Info.into())
        .line("Collections, info"),
    say(("panel.before", "The tab before, at the right"), &["["], |library| beside(library, -1))
        .line("Tab before, after"),
    say(("panel.after", "The tab after, at the right"), &["]"], |library| beside(library, 1))
        .line("Tab before, after"),
    info(("info.found", "Info: Found"), |library| telling(library, About::Found)),
    info(("info.camera", "Info: Camera"), |library| telling(library, About::Camera)),
    info(("info.place", "Info: Place"), |library| telling(library, About::Place)),
    info(("info.rights", "Info: Rights"), |library| telling(library, About::Rights)),
];
