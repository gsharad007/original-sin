//! What the finder offers beside the menus' actions: marking and naming,
//! every edit and tool, every tab, and what the collection on show allows.

use sin_catalog::develop::{Adjust, Develop, Finish};
use sin_catalog::{Collection, Edit, Label, Rating};

use crate::app::Msg;
use crate::app::library::retouch::{Brush, Msg as Retouch};
use crate::app::library::{
    About, Field, Kit, Library, Section, edit, faces, family, judging, looks, viewer,
};

/// One thing to do: its name, its key if it has one, and what does it.
pub(crate) struct Doable {
    pub name: String,
    pub keys: &'static str,
    pub msgs: Vec<Msg>,
}

fn does(name: impl Into<String>, keys: &'static str, msg: impl Into<Msg>) -> Doable {
    Doable { name: name.into(), keys, msgs: vec![msg.into()] }
}

const fn several(name: String, msgs: Vec<Msg>) -> Doable {
    Doable { name, keys: "", msgs }
}

pub(crate) fn all(library: &Library) -> Vec<Doable> {
    let always = writing().into_iter().chain(marking()).chain(fixing());
    let now = looking(library).into_iter().chain(tools(library)).chain(tabs(library));
    always.chain(now).chain(joining(library)).chain(here(library)).collect()
}

fn writing() -> [Doable; 4] {
    [
        ("Add a tag\u{2026}", "T", Field::Tag),
        ("Add to an album\u{2026}", "A", Field::Album),
        ("Name a person\u{2026}", "W", Field::Person),
        ("Write a caption\u{2026}", "D", Field::Caption),
    ]
    .map(|(name, keys, field)| does(name, keys, looks::Msg::Write(field)))
}

const STARS: [(&str, &str); 6] = [
    ("No stars", "0"),
    ("1 star", "1"),
    ("2 stars", "2"),
    ("3 stars", "3"),
    ("4 stars", "4"),
    ("5 stars", "5"),
];

fn mark(name: impl Into<String>, keys: &'static str, edit: Edit) -> Doable {
    does(name, keys, edit::Msg::Apply(edit))
}

/// Stars and colour labels.
fn marking() -> impl Iterator<Item = Doable> {
    let stars = (0..).zip(STARS).filter_map(|(count, (name, keys))| {
        Rating::new(count).map(|rating| mark(name, keys, Edit::Rate(rating)))
    });
    let labels = Label::ALL.into_iter().zip(["6", "7", "8", "9", "V"]);
    let named = |label: Label| format!("{} label", label.name());
    let labels =
        labels.map(move |(label, keys)| mark(named(label), keys, Edit::Label(Some(label))));
    stars.chain(labels).chain([mark("No colour label", "", Edit::Label(None))])
}

/// Looking at the photo in focus.
fn looking(library: &Library) -> Vec<Doable> {
    let Some(at) = library.current() else { return Vec::new() };
    let boxes = faces::Msg::Boxes(!library.faces.boxes);
    vec![
        does("Open the photo", "Enter", viewer::Msg::Open(at)),
        does("Compare with the next photo", "C", viewer::Msg::Compare),
        does("Show or hide the boxes round faces", "N", boxes),
    ]
}

const FIXES: [(&str, Adjust); 6] = [
    ("I'm feeling lucky: contrast and colour", Adjust::Lucky),
    ("Auto contrast", Adjust::AutoContrast(true)),
    ("Auto colour", Adjust::AutoColour(true)),
    ("Black & white", Adjust::Finish(Finish::BlackWhite)),
    ("Sepia", Adjust::Finish(Finish::Sepia)),
    ("Remove the crop", Adjust::Crop(None)),
];

/// The edits made in one go, to every chosen photo.
fn fixing() -> impl Iterator<Item = Doable> {
    let fixes = FIXES.into_iter().map(|(name, change)| (name, Retouch::Adjust(change)));
    let reset = Retouch::Adjust(Adjust::All(Develop::default()));
    let all = [
        ("Copy edits", Retouch::Copy),
        ("Paste edits", Retouch::Paste),
        ("Reset all edits", reset),
    ];
    fixes.chain(all).map(|(name, msg)| does(name, "", msg))
}

/// The tools worked by hand, each with the tab it is on.
const TOOLS: [(&str, Kit, Brush); 8] = [
    ("Crop\u{2026}", Kit::Fix, Brush::Crop),
    ("Fix red eyes\u{2026}", Kit::Fix, Brush::RedEye),
    ("Heal a blemish\u{2026}", Kit::Fix, Brush::Heal),
    ("Clone a part\u{2026}", Kit::Fix, Brush::Clone),
    ("Pick the white balance\u{2026}", Kit::Colour, Brush::Neutral),
    ("Change a round area\u{2026}", Kit::Areas, Brush::Radial),
    ("Fade a change across\u{2026}", Kit::Areas, Brush::Graduated),
    ("Focal black & white\u{2026}", Kit::Effects, Brush::Focal),
];

fn tools(library: &Library) -> Vec<Doable> {
    let Some(at) = library.current() else { return Vec::new() };
    let tab = |kit: &Kit| several(format!("Edit: {}", kit.name()), editing(library, at, *kit));
    let tool = |(name, kit, brush): (&str, Kit, Brush)| {
        let take = Retouch::Brush(Some(brush)).into();
        several(name.to_owned(), editing(library, at, kit).into_iter().chain([take]).collect())
    };
    TOOLS.into_iter().map(tool).chain(Kit::ALL.iter().map(tab)).collect()
}

/// The photo open with this tab of the edits, as far as it is not already.
fn editing(library: &Library, at: usize, kit: Kit) -> Vec<Msg> {
    let shut = library.viewer.is_none();
    let open = shut.then(|| viewer::Msg::Open(at).into());
    let panel = (shut || !library.retouch.open).then(|| Retouch::Panel(true).into());
    open.into_iter().chain(panel).chain([looks::Msg::Kit(kit).into()]).collect()
}

/// The tabs of the collections and of what is said of a photo.
fn tabs(library: &Library) -> impl Iterator<Item = Doable> {
    let list = |tab: &Section| several(format!("List: {}", tab.name()), listing(library, *tab));
    let info = |tab: &About| several(format!("Info: {}", tab.name()), telling(library, *tab));
    Section::ALL.iter().map(list).chain(About::ALL.iter().map(info))
}

/// This tab of the collections, their panel shown if it is hidden.
fn listing(library: &Library, tab: Section) -> Vec<Msg> {
    let shown = (!library.looks.collections).then_some(looks::Msg::Collections);
    shown.into_iter().chain([looks::Msg::Section(tab)]).map(Msg::from).collect()
}

/// This tab of the info, in place of the edits if those are open.
fn telling(library: &Library, tab: About) -> Vec<Msg> {
    let edits = library.retouch.open.then(|| Retouch::Panel(false).into());
    let shown = (!library.looks.info).then(|| looks::Msg::Info.into());
    edits.into_iter().chain(shown).chain([looks::Msg::About(tab).into()]).collect()
}

/// Each album to put photos in, and each preset to give them.
fn joining(library: &Library) -> Vec<Doable> {
    let album = |name: &str| {
        let draft = edit::Msg::Draft(Field::Album, name.to_owned());
        let msgs = [draft, edit::Msg::Commit(Field::Album)].map(Msg::from).into();
        several(format!("Add to {name}"), msgs)
    };
    let preset = |(at, name)| does(format!("Give the look {name}"), "", Retouch::ApplyPreset(at));
    let presets = library.retouch.presets.iter().map(|kept| &kept.name).enumerate();
    library.catalog.albums.names().map(album).chain(presets.map(preset)).collect()
}

/// What a right click on the collection on show offers.
fn here(library: &Library) -> Vec<Doable> {
    let forget = |name: &String| edit::Msg::ForgetSearch(name.clone());
    match &library.collection {
        Collection::Album(name) => album(library, name),
        Collection::Search(name) => vec![does("Forget this search", "", forget(name))],
        Collection::Bursts => vec![does("Keep the best of each burst", "", judging::Msg::KeepBest)],
        _ => Vec::new(),
    }
}

fn album(library: &Library, name: &str) -> Vec<Doable> {
    let share = does("Share this album\u{2026}", "", family::Msg::Open(name.to_owned()));
    let stop = || does("Stop keeping this album shared", "", family::Msg::Stop(name.to_owned()));
    let stop = library.shares.get(name).map(|_| stop());
    let delete = does("Delete this album", "", edit::Msg::DeleteAlbum(name.to_owned()));
    [Some(share), stop, Some(delete)].into_iter().flatten().collect()
}
