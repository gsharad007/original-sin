//! Everything a key can do, in one list. Each command has an id that
//! settings know it by, its name, its usual keys, and where it applies;
//! the keys themselves, the finder, the menus, the hints under the pointer
//! and the page of keys all read it, so they always agree.

mod filing;
mod going;
mod hands;
mod looking;
mod making;
mod marking;
mod place;
mod shown;
mod tools;

use sin_catalog::develop::{Adjust, Develop};

use crate::app::Msg;
use crate::app::keymap::Keymap;
use crate::app::library::{Library, Section};

pub(crate) use making::{FINDING, KEEPING, MAKING, PLACING, SHARING};
pub(crate) use place::Place;
pub(crate) use shown::{buttons, shown};

/// What a command does, in more words than its name.
#[derive(Clone, Copy)]
enum Hint {
    None,
    Says(&'static str),
    /// What it does with a model, and how many megabytes that takes to
    /// fetch the first time.
    Fetches(&'static str, u64),
}

/// A slider of the edits moved while a key is held.
#[derive(Clone, Copy)]
pub(crate) struct Slide {
    pub name: &'static str,
    pub value: fn(&Develop) -> i8,
    pub make: fn(i8) -> Adjust,
}

/// Getting about the window itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Letters,
    /// So many panels on.
    Panel(isize),
}

#[derive(Clone, Copy)]
pub(crate) enum Does {
    Say(fn(&Library) -> Msg),
    Several(fn(&Library) -> Vec<Msg>),
    /// Goes to one of the lists of collections.
    List(Section),
    /// Moves a slider with the arrows for as long as it is held.
    Slide(Slide),
    Go(Way),
    /// What is on screen answers it, as only that knows how.
    Here,
}

#[derive(Clone, Copy)]
pub(crate) struct Command {
    pub id: &'static str,
    pub name: &'static str,
    usual: &'static [&'static str],
    /// What the page of keys calls it, together with those beside it that
    /// it calls the same.
    pub line: &'static str,
    hint: Hint,
    pub does: Does,
}

type Keys = &'static [&'static str];
/// A command's id and its name.
type Title = (&'static str, &'static str);

const fn does(title: Title, usual: Keys, does: Does) -> Command {
    let (id, name) = title;
    Command { id, name, usual, line: name, hint: Hint::None, does }
}

const fn say(title: Title, usual: Keys, msg: fn(&Library) -> Msg) -> Command {
    does(title, usual, Does::Say(msg))
}

const fn here(title: Title, usual: Keys) -> Command {
    does(title, usual, Does::Here)
}

impl Command {
    const fn line(self, line: &'static str) -> Self {
        Self { line, ..self }
    }

    const fn hint(self, hint: Hint) -> Self {
        Self { hint, ..self }
    }

    pub(crate) fn keys(self, keymap: &Keymap) -> Vec<&str> {
        keymap.keys(self.id, self.usual)
    }

    /// What it says at once; nothing for what the window itself or what is
    /// on screen answers.
    pub(crate) fn msgs(self, library: &Library) -> Vec<Msg> {
        match self.does {
            Does::Say(msg) => vec![msg(library)],
            Does::Several(msgs) => msgs(library),
            Does::List(section) => going::listing(library, section),
            Does::Slide(_) | Does::Go(_) | Does::Here => Vec::new(),
        }
    }
}

/// Commands that belong together, all in one place.
pub(crate) struct Group {
    pub name: &'static str,
    pub place: Place,
    pub commands: &'static [Command],
}

const fn group(name: &'static str, place: Place, commands: &'static [Command]) -> Group {
    Group { name, place, commands }
}

/// Every command there is, the most used first.
const GROUPS: [Group; 27] = [
    group("Anywhere", Place::Everywhere, &going::EVERYWHERE),
    group("Anywhere", Place::Window, &going::WINDOW),
    group("Go to", Place::Window, &going::TABS),
    group("Go to", Place::Photos, &going::LISTS),
    group("Marking", Place::Marks, &marking::STARS),
    group("Marking", Place::Marks, &marking::LABELS),
    group("Marking", Place::Photos, &marking::FLAGS),
    group("Marking", Place::Marks, &marking::TURNS),
    group("Marking", Place::Photos, &marking::WORDS),
    group("Marking", Place::Photos, &marking::AGAIN),
    group("All photos", Place::Moves, &looking::MOVES),
    group("All photos", Place::Grid, &looking::GRID),
    group("Order", Place::Grid, &looking::ORDERS),
    group("One photo", Place::Viewer, &looking::VIEWER),
    group("One photo", Place::Zoom, &looking::ZOOM),
    group("Panels", Place::Photos, &looking::PANELS),
    group("Files", Place::Photos, &filing::FILES),
    group("Files", Place::Photos, &SHARING),
    group("Files", Place::Photos, &MAKING),
    group("Finding", Place::Photos, &FINDING),
    group("Finding", Place::Photos, &PLACING),
    group("Finding", Place::Photos, &KEEPING),
    group("Editing", Place::Photos, &tools::EDITS),
    group("Hold, then arrows", Place::Viewer, &hands::SLIDES),
    group("Tool in hand", Place::Hand, &hands::HAND),
    group("Sorting through", Place::Sorting, &hands::SORTING),
    group("Video", Place::Video, &hands::VIDEO),
];

/// The commands of the other pages.
const PAGES: [Group; 2] = [
    group("Map", Place::Map, &going::MAP),
    group("Import: photos in doubt", Place::Review, &going::REVIEW),
];

pub(crate) fn groups() -> impl Iterator<Item = &'static Group> {
    GROUPS.iter().chain(&PAGES)
}

/// Every command with where it applies.
pub(crate) fn all() -> impl Iterator<Item = (Place, &'static Command)> {
    groups().flat_map(|group| group.commands.iter().map(move |command| (group.place, command)))
}

pub(crate) fn find(id: &str) -> Option<&'static Command> {
    all().map(|(_, command)| command).find(|command| command.id == id)
}

/// What the finder offers in these places: a name, its keys and what it
/// says.
pub(crate) fn offered<'a>(
    library: &'a Library,
    places: &'a [Place],
) -> impl Iterator<Item = (&'static Command, Vec<Msg>)> + 'a {
    let there = |place: &Place| place.is_offered() || places.contains(place);
    let said = move |(_, command): (Place, &'static Command)| (command, command.msgs(library));
    all().filter(move |(place, _)| there(place)).map(said).filter(|(_, msgs)| !msgs.is_empty())
}

#[cfg(test)]
mod tests;
