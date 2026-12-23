//! What a key says of a photo. With Shift, stars and flags also go on to
//! the next photo; the others do too while that is switched on.

use sin_catalog::{Edit, Flag, Label, Rating, Rotation};

use super::{Command, Does, Title, does, say};
use crate::app::Msg;
use crate::app::library::{Field, Library, browse, edit, looks};

/// The photo after the one in focus, if one photo is marked at a time.
fn next(library: &Library) -> Option<Msg> {
    let single = library.viewer.is_some() || library.selected.len() < 2;
    let at = library.current().filter(|_| single && library.sorting.is_none())?;
    let next = library.neighbour(at, 1).filter(|&next| next != at);
    next.map(|next| browse::Msg::GoOn(next).into())
}

fn onwards(library: &Library, edit: Edit) -> Vec<Msg> {
    std::iter::once(edit::Msg::Apply(edit).into()).chain(next(library)).collect()
}

fn marked(library: &Library, edit: Edit) -> Vec<Msg> {
    if library.looks.after == looks::After::Next {
        onwards(library, edit)
    } else {
        vec![edit::Msg::Apply(edit).into()]
    }
}

fn stars(count: u8) -> Edit {
    Edit::Rate(Rating::new(count).unwrap_or_default())
}

type Said = fn(&Library) -> Vec<Msg>;

const fn mark(title: Title, keys: super::Keys, said: Said) -> Command {
    does(title, keys, Does::Several(said))
}

const NEXT_STARS: &str = "Stars, then the next photo";

pub(super) const STARS: [Command; 11] = [
    mark(("mark.0", "No stars"), &["0"], |l| marked(l, stars(0))),
    mark(("mark.1", "1 star"), &["1"], |l| marked(l, stars(1))).line("Stars"),
    mark(("mark.2", "2 stars"), &["2"], |l| marked(l, stars(2))).line("Stars"),
    mark(("mark.3", "3 stars"), &["3"], |l| marked(l, stars(3))).line("Stars"),
    mark(("mark.4", "4 stars"), &["4"], |l| marked(l, stars(4))).line("Stars"),
    mark(("mark.5", "5 stars"), &["5"], |l| marked(l, stars(5))).line("Stars"),
    mark(("next.1", "1 star, then the next photo"), &["Shift+1"], |l| onwards(l, stars(1)))
        .line(NEXT_STARS),
    mark(("next.2", "2 stars, then the next photo"), &["Shift+2"], |l| onwards(l, stars(2)))
        .line(NEXT_STARS),
    mark(("next.3", "3 stars, then the next photo"), &["Shift+3"], |l| onwards(l, stars(3)))
        .line(NEXT_STARS),
    mark(("next.4", "4 stars, then the next photo"), &["Shift+4"], |l| onwards(l, stars(4)))
        .line(NEXT_STARS),
    mark(("next.5", "5 stars, then the next photo"), &["Shift+5"], |l| onwards(l, stars(5)))
        .line(NEXT_STARS),
];

fn label(library: &Library, label: Label) -> Vec<Msg> {
    marked(library, Edit::Label(Some(label)))
}

const LABEL: &str = "Colour labels, left to right";

pub(super) const LABELS: [Command; 6] = [
    mark(("mark.red", "Red label"), &["6"], |l| label(l, Label::Red)).line(LABEL),
    mark(("mark.yellow", "Yellow label"), &["7"], |l| label(l, Label::Yellow)).line(LABEL),
    mark(("mark.green", "Green label"), &["8"], |l| label(l, Label::Green)).line(LABEL),
    mark(("mark.blue", "Blue label"), &["9"], |l| label(l, Label::Blue)).line(LABEL),
    mark(("mark.purple", "Purple label"), &["V"], |l| label(l, Label::Purple)).line(LABEL),
    mark(("mark.no-label", "No colour label"), &[], |l| marked(l, Edit::Label(None))),
];

fn favourite(library: &Library) -> Edit {
    let photo = library.current().and_then(|at| library.catalog.get(at));
    Edit::Favorite(!photo.is_some_and(|photo| photo.meta.favorite))
}

const NEXT_FLAG: &str = "Pick, reject, then the next";

pub(super) const FLAGS: [Command; 6] = [
    mark(("mark.favourite", "Favourite, or no longer"), &["F"], |l| marked(l, favourite(l)))
        .line("Favourite"),
    mark(("mark.pick", "Pick"), &["P"], |l| marked(l, Edit::Flag(Flag::Picked)))
        .line("Pick, reject, neither"),
    mark(("mark.reject", "Reject"), &["X"], |l| marked(l, Edit::Flag(Flag::Rejected)))
        .line("Pick, reject, neither"),
    mark(("mark.unflag", "Unflag"), &["U"], |l| marked(l, Edit::Flag(Flag::Unflagged)))
        .line("Pick, reject, neither"),
    mark(("next.pick", "Pick, then the next photo"), &["Shift+P"], |l| {
        onwards(l, Edit::Flag(Flag::Picked))
    })
    .line(NEXT_FLAG),
    mark(("next.reject", "Reject, then the next photo"), &["Shift+X"], |l| {
        onwards(l, Edit::Flag(Flag::Rejected))
    })
    .line(NEXT_FLAG),
];

fn turned(quarters: u8) -> Msg {
    edit::Msg::Apply(Edit::Rotate(Rotation::quarter_turns(quarters))).into()
}

pub(super) const TURNS: [Command; 2] = [
    say(("mark.left", "Turn left"), &["L"], |_| turned(3)).line("Turn left, right"),
    say(("mark.right", "Turn right"), &["R"], |_| turned(1)).line("Turn left, right"),
];

fn write(field: Field) -> Msg {
    looks::Msg::Write(field).into()
}

pub(super) const WORDS: [Command; 4] = [
    say(("write.tag", "Add a tag\u{2026}"), &["T"], |_| write(Field::Tag)),
    say(("write.album", "Add to an album\u{2026}"), &["A"], |_| write(Field::Album)),
    say(("write.person", "Name a person\u{2026}"), &["W"], |_| write(Field::Person)),
    say(("write.caption", "Write a caption\u{2026}"), &["D"], |_| write(Field::Caption)),
];

pub(super) const AGAIN: [Command; 5] = [
    say(("again.repeat", "Repeat the last change"), &["."], |_| edit::Msg::Repeat.into()),
    does(
        ("again.next", "Repeat it on the next photo"),
        &["Shift+."],
        Does::Several(|library| {
            next(library).into_iter().chain([edit::Msg::Repeat.into()]).collect()
        }),
    ),
    say(("again.advance", "Go on to the next photo after marking, or stay"), &["Ctrl+M"], |_| {
        looks::Msg::Advance.into()
    })
    .line("Go on after marking, or stay"),
    say(("again.undo", "Undo"), &["Ctrl+Z"], |_| edit::Msg::Undo.into()),
    say(("again.redo", "Redo"), &["Ctrl+Shift+Z", "Ctrl+Y"], |_| edit::Msg::Redo.into()),
];
