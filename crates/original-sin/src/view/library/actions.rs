//! Every action by name, its keys and what it does: the one list the menus
//! and the finder both read, so what is in one is in the other.

use std::borrow::Cow;

use eframe::egui::{self, Button};
use sin_catalog::{Edit, Flag, Rotation, SortKey};
use sin_cloud::models;

use super::muted;
use crate::app::Msg;
use crate::app::library::{
    Library, Tool, browse, collage, describe, edit, faces, family, judging, load, looks, merge,
    organise, print, prints, slideshow, sorting, stitch, studying, things, tools, writeback,
    writing,
};

/// What an action does, in more words than its name.
#[derive(Clone, Copy)]
enum Hint {
    None,
    Says(&'static str),
    /// What it does with a model, and how many megabytes that takes to
    /// fetch the first time.
    Fetches(&'static str, u64),
}

use Hint::{Fetches, None as Plain, Says};

#[derive(Clone, Copy)]
pub(crate) struct Action {
    pub name: &'static str,
    pub keys: &'static str,
    hint: Hint,
    msg: fn(&Library) -> Msg,
}

const fn act(name: &'static str, hint: Hint, msg: fn(&Library) -> Msg) -> Action {
    Action { name, keys: "", hint, msg }
}

const fn key(name: &'static str, keys: &'static str, msg: fn(&Library) -> Msg) -> Action {
    Action { name, keys, hint: Plain, msg }
}

fn run(tool: Tool) -> Msg {
    tools::Msg::Run(tool).into()
}

fn apply(change: Edit) -> Msg {
    edit::Msg::Apply(change).into()
}

impl Action {
    pub(crate) fn msg(self, library: &Library) -> Msg {
        (self.msg)(library)
    }

    /// What it does, and what it fetches the first time and where it runs.
    fn hint(self) -> Option<Cow<'static, str>> {
        match self.hint {
            Plain => None,
            Says(what) => Some(Cow::Borrowed(what)),
            Fetches(what, megabytes) => Some(Cow::Owned(format!(
                "{what} The first time, it downloads {megabytes} MB from GitHub. Your photos \
                    never leave this computer."
            ))),
        }
    }

    /// A menu's button for it, with its keys beside its name.
    fn button(self, library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
        let button = Button::new(self.name);
        let plain = self.keys.is_empty();
        let shown = ui.add(if plain { button } else { button.right_text(muted(self.keys)) });
        let shown = match self.hint() {
            Some(hint) => shown.on_hover_text(hint),
            None => shown,
        };
        shown.clicked().then(|| self.msg(library))
    }
}

/// The buttons of these actions, and what was clicked.
pub(super) fn buttons(actions: &[Action], library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    actions.iter().filter_map(|action| action.button(library, ui)).collect()
}

/// Making something new of the chosen photos.
pub(super) const MAKING: [Action; 6] = [
    act("Make a collage\u{2026}", Plain, |_| collage::Msg::Open.into()),
    act("Make a slideshow video\u{2026}", Plain, |_| slideshow::Msg::Open.into()),
    act("Contact sheet\u{2026}", Plain, |_| run(Tool::ContactSheet)),
    act("Stitch a panorama", Plain, |_| stitch::Msg::Start.into()),
    act("Merge exposures (HDR)", Plain, |_| merge::Msg::Start.into()),
    act("Split scanned prints", SPLIT, |_| prints::Msg::Start.into()),
];

const SPLIT: Hint = Says(
    "Finds each print laid on the scanner in the chosen scans, straightens it and saves it beside \
        the scan as a photo of its own. Leave a gap around each print.",
);

/// Giving the chosen photos to others.
pub(super) const SHARING: [Action; 5] = [
    key("Export copies\u{2026}", "Ctrl+E", |_| run(Tool::Export)),
    key("Print\u{2026}", "Ctrl+P", |_| print::Msg::Open.into()),
    act("Make a web gallery\u{2026}", GALLERY, |_| run(Tool::Gallery)),
    act("Upload to Google Drive\u{2026}", UPLOAD, |_| run(Tool::Upload)),
    act("Update shared albums", SHARED, |_| family::Msg::Update.into()),
];

const GALLERY: Hint = Says(
    "A page of the photos with their captions, in a new folder, to open in any browser, copy to a \
        stick or put on a website. It needs no internet.",
);
const UPLOAD: Hint = Says(
    "Copies made as the export settings say, in a new folder in your Google Drive. Set up Google \
        Drive under Import first.",
);
const SHARED: Hint = Says(
    "Sends the shared albums' new and changed photos to their Drive folders, takes out those no \
        longer in them, and brings in what family added. Right-click an album to share it.",
);

/// Looking at photos so they can be found by what is in them.
pub(super) const FINDING: [Action; 7] = [
    act("Find everything in photos", EVERYTHING, |_| studying::Msg::Everything.into()),
    act("Find blurry photos, shut eyes and bursts", FLAWS, |_| judging::Msg::Judge.into()),
    act("Find copies and look-alikes", Plain, |_| run(Tool::LookAlikes)),
    act("Find what photos show", THINGS, |_| things::Msg::Find.into()),
    act("Find and group faces", FACES, |_| faces::Msg::Find.into()),
    act("Read text in photos", WORDS, |_| writing::Msg::Read.into()),
    act("Learn to search by description", LEARN, |_| describe::Msg::Learn.into()),
];

const EVERYTHING: Hint = Fetches(
    "Does all of these, one after another, while you carry on.",
    models::THINGS_MODEL_MEGABYTES
        + models::FACE_MODEL_MEGABYTES
        + models::TEXT_MEGABYTES
        + models::CLIP_MEGABYTES,
);
const FLAWS: Hint = Says(
    "Looks at every photo for blur and for eyes shut, and finds photos taken in quick runs, so \
        you can choose which to keep under Blurry, Eyes shut and Bursts. Nothing is downloaded \
        and your photos never leave this computer.",
);
const THINGS: Hint = Fetches(
    "Names what every photo shows (dog, beach, church, pizza\u{2026}), so you can search for it \
        and browse it under Things.",
    models::THINGS_MODEL_MEGABYTES,
);
const FACES: Hint = Fetches(
    "Finds faces in every photo and gathers look-alikes under Unnamed faces.",
    models::FACE_MODEL_MEGABYTES,
);
const WORDS: Hint = Fetches(
    "Reads the words written in every photo (signs, shirts, menus, whiteboards), so you can find \
        a photo by them with text:word in the search box.",
    models::TEXT_MEGABYTES,
);
const LEARN: Hint = Fetches(
    "Looks at every photo once, so you can find photos by describing them (kids on a beach at \
        sunset) with Describe beside the search box.",
    models::CLIP_MEGABYTES,
);

/// Placing photos and naming their places.
pub(super) const PLACING: [Action; 2] = [
    act("Geotag from a track or location history\u{2026}", Plain, |_| run(Tool::Geotag)),
    act("Name places (GeoNames)", Plain, |_| run(Tool::NamePlaces)),
];

/// Keeping the library itself.
pub(super) const KEEPING: [Action; 2] = [
    act("Reload library", Plain, |_| load::Msg::Reload.into()),
    act("Import Picasa stars, tags and albums", Plain, |_| run(Tool::Picasa)),
];

/// What can be said about the chosen photos by one key.
const JUDGING: [Action; 6] = [
    key("Favourite", "F", |_| apply(Edit::Favorite(true))),
    key("Pick", "P", |_| apply(Edit::Flag(Flag::Picked))),
    key("Reject", "X", |_| apply(Edit::Flag(Flag::Rejected))),
    key("Unflag", "U", |_| apply(Edit::Flag(Flag::Unflagged))),
    key("Turn right", "R", |_| apply(Edit::Rotate(Rotation::quarter_turns(1)))),
    key("Turn left", "L", |_| apply(Edit::Rotate(Rotation::quarter_turns(3)))),
];

/// What can be done with the chosen photos' files.
const FILING: [Action; 7] = [
    key("Rename\u{2026}", "F2", |_| organise::Msg::Rename.into()),
    act("Move to folder\u{2026}", Plain, |_| organise::Msg::Move.into()),
    key("Move to trash\u{2026}", "Del", |_| organise::Msg::Trash.into()),
    key("Make virtual copy", "Ctrl+'", |_| organise::Msg::VirtualCopy.into()),
    act("Show in folder", Plain, |_| run(Tool::ShowInFolder)),
    act("Open in default app", Plain, |_| run(Tool::OpenFile)),
    act("Write details into the chosen photos", Plain, |_| writeback::Msg::Chosen.into()),
];

/// What changes what is on screen.
const LOOKING: [Action; 14] = [
    key("Undo", "Ctrl+Z", |_| edit::Msg::Undo.into()),
    key("Redo", "Ctrl+Shift+Z", |_| edit::Msg::Redo.into()),
    key("Choose all photos", "Ctrl+A", |_| browse::Msg::SelectAll.into()),
    key("Show or hide the info panel", "I", |_| looks::Msg::Info.into()),
    key("Show or hide the collections", "B", |_| looks::Msg::Collections.into()),
    act("Show whole photos, or fill the squares", Plain, |_| looks::Msg::Whole.into()),
    act("Highlights: only the best photos, or all", Plain, |library| {
        browse::Msg::Highlights(library.highlights.is_none()).into()
    }),
    act("Sort through photos one at a time", Plain, |_| sorting::Msg::Start.into()),
    act("Order by date taken", Plain, |_| browse::Msg::SortBy(SortKey::Date).into()),
    act("Order by name", Plain, |_| browse::Msg::SortBy(SortKey::Name).into()),
    act("Order by rating", Plain, |_| browse::Msg::SortBy(SortKey::Rating).into()),
    act("Order by file size", Plain, |_| browse::Msg::SortBy(SortKey::Size).into()),
    act("Order by folder", Plain, |_| browse::Msg::SortBy(SortKey::Folder).into()),
    act("Reverse the order", Plain, |_| browse::Msg::Reverse.into()),
];

const GROUPS: [&[Action]; 8] =
    [&JUDGING, &SHARING, &FILING, &LOOKING, &MAKING, &FINDING, &PLACING, &KEEPING];

/// Every action there is, the most used first.
pub(crate) fn all() -> impl Iterator<Item = Action> {
    GROUPS.into_iter().flatten().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_a_name_of_its_own() {
        let names: std::collections::BTreeSet<_> = all().map(|action| action.name).collect();
        assert_eq!(names.len(), all().count());
    }
}
