//! Keyboard shortcuts, much like Picasa, Lightroom and `FastStone`:
//! 0-5 stars, P pick, X reject, U unflag, 6-9 colour labels, F favourite,
//! R and L turn, arrows move, Enter views, Esc goes back, Space plays,
//! Ctrl+Z undoes and Ctrl+Shift+Z or Ctrl+Y redoes. E opens the photo with
//! the edit panel. F2 renames, Delete asks to move to the trash, Ctrl+'
//! makes a virtual copy, Ctrl+P prints and Ctrl+E exports. I and B show or
//! hide the panels, and the square brackets go through the right one's
//! tabs. T, A, W and D go to the fields for tags, albums, people and the
//! caption. Ctrl with the arrows moves without choosing, and Space chooses
//! one photo more. The sheet of keys lists them all.

use eframe::egui::{self, Key, Modifiers};
use sin_catalog::{Edit, Flag, Label, Rating, Rotation};

use super::layout::Layout;
use crate::app::Msg;
use crate::app::library::browse::{self, Click};
use crate::app::library::{Field, Library, THUMB_SIZES, Tool, Zoom, looks, sorting, tools, viewer};
use crate::view::reach;

const STARS: [Key; 6] = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
const LABELS: [(Key, Label); 5] = [
    (Key::Num6, Label::Red),
    (Key::Num7, Label::Yellow),
    (Key::Num8, Label::Green),
    (Key::Num9, Label::Blue),
    (Key::V, Label::Purple),
];

/// Whether `key` was pressed without Ctrl (Cmd on a Mac), judged by the
/// key's own event: Ctrl may be let go again within the same frame. While
/// a slider or button has the keyboard, the keys that work it are its own.
fn pressed(ui: &egui::Ui, key: Key) -> bool {
    let own = OWN.contains(&key) && ui.ctx().egui_wants_keyboard_input();
    let down = |event: &egui::Event| {
        matches!(event, egui::Event::Key { key: down, pressed: true, modifiers, .. }
            if *down == key && !modifiers.command)
    };
    !own && ui.input(|input| input.events.iter().any(down))
}

/// The keys that a slider or button answers itself.
const OWN: [Key; 6] =
    [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Space, Key::Enter];

/// Whether keys belong to something else: a text field or an open dialog.
fn elsewhere(library: &Library, ui: &egui::Ui) -> bool {
    let summary = library.sorting.is_some() && library.viewer.is_none();
    let over = ui.memory(|memory| memory.top_modal_layer().is_some());
    reach::typing(ui.ctx()) || over || in_dialog(library) || summary
}

const fn in_dialog(library: &Library) -> bool {
    let making = library.printing.open || library.collaging.open || library.slideshowing.open;
    let about = library.growing.person.is_some() || library.sharing.album.is_some();
    library.organising.asking() || making || about
}

/// Shortcuts that change the chosen photos, in the grid and the viewer alike.
pub(super) fn edits(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    if elsewhere(library, ui) {
        return Vec::new();
    }
    let favorite =
        library.current().and_then(|at| library.catalog.get(at)).is_some_and(|e| e.meta.favorite);
    let mut picked: Vec<Msg> = marks(ui)
        .chain(simple(ui, favorite))
        .map(|edit| crate::app::library::edit::Msg::Apply(edit).into())
        .collect();
    picked.extend(history(ui));
    picked.extend(files(ui));
    picked.extend(panels(ui));
    picked.extend(turned(library, ui));
    picked.extend(fields(ui));
    picked
}

/// The square brackets go to the tab before or after, of the edits or of
/// what is said of the photo.
fn turned(library: &Library, ui: &egui::Ui) -> Option<Msg> {
    let steps = [(Key::OpenBracket, -1), (Key::CloseBracket, 1)];
    let (_, by) = steps.into_iter().find(|&(key, _)| pressed(ui, key))?;
    let editing = library.retouch.open && library.viewer.is_some();
    let kit = looks::Msg::Kit(library.looks.kit.beside(by));
    let about = looks::Msg::About(library.looks.about.beside(by));
    Some(if editing { kit } else { about }.into())
}

/// The fields a letter goes to.
const FIELDS: [(Key, Field); 4] = [
    (Key::T, Field::Tag),
    (Key::A, Field::Album),
    (Key::W, Field::Person),
    (Key::D, Field::Caption),
];

fn fields(ui: &egui::Ui) -> Option<Msg> {
    let field = FIELDS.into_iter().find(|&(key, _)| pressed(ui, key))?.1;
    Some(looks::Msg::Write(field).into())
}

/// I shows or hides the info panel, and B the collections.
fn panels(ui: &egui::Ui) -> Option<Msg> {
    let panels = [(Key::I, looks::Msg::Info), (Key::B, looks::Msg::Collections)];
    panels.into_iter().find(|&(key, _)| pressed(ui, key)).map(|(_, msg)| msg.into())
}

/// F2 renames; Delete asks to move to the trash; Ctrl+' makes a virtual
/// copy; Ctrl+P prints and Ctrl+E exports.
fn files(ui: &egui::Ui) -> Option<Msg> {
    use crate::app::library::organise::Msg as Organise;
    if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::P)) {
        return Some(crate::app::library::print::Msg::Open.into());
    }
    if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Quote)) {
        return Some(Organise::VirtualCopy.into());
    }
    if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::E)) {
        return Some(tools::Msg::Run(Tool::Export).into());
    }
    if pressed(ui, Key::F2) {
        return Some(Organise::Rename.into());
    }
    pressed(ui, Key::Delete).then(|| Organise::Trash.into())
}

/// Ctrl+Z undoes; Ctrl+Shift+Z and Ctrl+Y redo.
fn history(ui: &egui::Ui) -> Option<Msg> {
    use crate::app::library::edit::Msg as Edit;
    let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
    let redo = pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
        || pressed(Modifiers::COMMAND, Key::Y);
    if redo {
        return Some(Edit::Redo.into());
    }
    pressed(Modifiers::COMMAND, Key::Z).then(|| Edit::Undo.into())
}

/// Stars and colour labels from the number keys.
fn marks(ui: &egui::Ui) -> impl Iterator<Item = Edit> {
    let stars = (0u8..)
        .zip(STARS)
        .filter(|(_, key)| pressed(ui, *key))
        .filter_map(|(n, _)| Rating::new(n))
        .map(Edit::Rate);
    let labels = LABELS
        .into_iter()
        .filter(|(key, _)| pressed(ui, *key))
        .map(|(_, label)| Edit::Label(Some(label)));
    stars.chain(labels).collect::<Vec<_>>().into_iter()
}

/// Flags, favourite and turning, one letter each.
fn simple(ui: &egui::Ui, favorite: bool) -> impl Iterator<Item = Edit> {
    let simple = [
        (Key::P, Edit::Flag(Flag::Picked)),
        (Key::X, Edit::Flag(Flag::Rejected)),
        (Key::U, Edit::Flag(Flag::Unflagged)),
        (Key::F, Edit::Favorite(!favorite)),
    ];
    let flags = simple.into_iter().filter(|(key, _)| pressed(ui, *key)).map(|(_, edit)| edit);
    flags.chain(turning(ui)).collect::<Vec<_>>().into_iter()
}

/// R turns right and L left.
fn turning(ui: &egui::Ui) -> impl Iterator<Item = Edit> {
    let turns = [
        (Key::R, Edit::Rotate(Rotation::quarter_turns(1))),
        (Key::L, Edit::Rotate(Rotation::quarter_turns(3))),
    ];
    let turns = turns.into_iter().filter(|(key, _)| pressed(ui, *key)).map(|(_, edit)| edit);
    turns.collect::<Vec<_>>().into_iter()
}

/// Moving around the grid as it is laid out.
pub(super) fn grid(library: &Library, layout: &Layout, ui: &egui::Ui) -> Vec<Msg> {
    if elsewhere(library, ui) {
        return Vec::new();
    }
    let mut messages = edits(library, ui);
    let shift = ui.input(|input| input.modifiers.shift);
    let target = moved(library, layout, way(|key| pressed(ui, key)));
    messages.extend(
        target.map(|at| browse::Msg::Click(Click { at, toggle: false, range: shift }).into()),
    );
    messages.extend(choosing(library, layout, ui));
    messages.extend(showing(library, ui));
    if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::A)) {
        messages.push(browse::Msg::SelectAll.into());
    }
    if pressed(ui, Key::Escape) {
        messages.push(browse::Msg::SelectNone.into());
    }
    messages.extend(opening(library, ui));
    messages
}

/// Ctrl with the keys that move goes to a photo without choosing it; Space
/// chooses the one gone to, or lets it go.
fn choosing(library: &Library, layout: &Layout, ui: &egui::Ui) -> Option<Msg> {
    let with = |key| ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
    let gone = moved(library, layout, way(with)).map(browse::Msg::Focus);
    let space = library.focus.filter(|_| pressed(ui, Key::Space));
    let chosen = space.map(|at| browse::Msg::Click(Click { at, toggle: true, range: false }));
    gone.or(chosen).map(Msg::from)
}

/// S sorts through the photos, H shows the highlights, and plus and minus
/// make the thumbnails larger and smaller.
fn showing(library: &Library, ui: &egui::Ui) -> Option<Msg> {
    let sort = pressed(ui, Key::S).then(|| sorting::Msg::Start.into());
    let best = browse::Msg::Highlights(library.highlights.is_none());
    let best = pressed(ui, Key::H).then(|| best.into());
    let sized = SIZES.into_iter().find(|&(key, _)| pressed(ui, key));
    let sized = sized.map(|(_, by)| (library.thumb_size * by).clamp(THUMB_SIZES.0, THUMB_SIZES.1));
    sized.map(|size| browse::Msg::ThumbSize(size).into()).or(best).or(sort)
}

const SIZES: [(Key, f32); 3] = [(Key::Plus, 1.25), (Key::Equals, 1.25), (Key::Minus, 0.8)];

/// Enter views the focused photo; E opens it for editing.
fn opening(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    let Some(at) = library.focus else { return Vec::new() };
    if pressed(ui, Key::E) {
        return super::retouch::open_editor(at).into();
    }
    pressed(ui, Key::Enter).then(|| viewer::Msg::Open(at).into()).into_iter().collect()
}

/// How many rows Page Up and Page Down move.
const PAGE: isize = 4;

/// The photo the arrow keys, Home, End and the page keys move to.
fn moved(library: &Library, layout: &Layout, way: Option<Move>) -> Option<usize> {
    let focus = library.focus?;
    let position = library.shown.iter().position(|&at| at == focus)?;
    let steps = match way? {
        Move::Along(steps) => steps,
        Move::Rows(rows) => layout.down(position, rows),
    };
    library.neighbour(focus, steps)
}

fn way(pressed: impl Fn(Key) -> bool) -> Option<Move> {
    MOVES.into_iter().find(|&(key, _)| pressed(key)).map(|(_, way)| way)
}

#[derive(Clone, Copy)]
enum Move {
    Along(isize),
    Rows(isize),
}

const MOVES: [(Key, Move); 8] = [
    (Key::ArrowLeft, Move::Along(-1)),
    (Key::ArrowRight, Move::Along(1)),
    (Key::ArrowUp, Move::Rows(-1)),
    (Key::ArrowDown, Move::Rows(1)),
    (Key::PageUp, Move::Rows(-PAGE)),
    (Key::PageDown, Move::Rows(PAGE)),
    (Key::Home, Move::Along(isize::MIN)),
    (Key::End, Move::Along(isize::MAX)),
];

/// Viewer keys: stepping, zoom, slideshow, compare, face boxes and closing.
pub(super) fn viewer(library: &Library, fitted: f32, ui: &egui::Ui) -> Vec<Msg> {
    if elsewhere(library, ui) {
        return Vec::new();
    }
    if library.sorting.is_some() {
        return sorting(library, fitted, ui);
    }
    let mut editing = retouching(library, ui);
    if pressed(ui, Key::N) {
        editing.push(crate::app::library::faces::Msg::Boxes(!library.faces.boxes).into());
    }
    let now = ui.input(|input| input.time);
    let moves = viewing(library, now, fitted)
        .into_iter()
        .filter(|(key, _)| pressed(ui, *key))
        .map(|(_, msg)| msg.into());
    editing.into_iter().chain(edits(library, ui)).chain(moves).collect()
}

fn viewing(library: &Library, now: f64, fitted: f32) -> [(Key, viewer::Msg); 11] {
    let zoomed = library.viewer.as_ref().is_some_and(|v| v.zoom != Zoom::Fit);
    [
        (Key::ArrowRight, viewer::Msg::Step(1)),
        (Key::PageDown, viewer::Msg::Step(1)),
        (Key::ArrowLeft, viewer::Msg::Step(-1)),
        (Key::PageUp, viewer::Msg::Step(-1)),
        (Key::Escape, viewer::Msg::Close),
        (Key::Space, viewer::Msg::Slideshow { now, interval: 4.0 }),
        (Key::Z, viewer::Msg::Zoom(if zoomed { Zoom::Fit } else { Zoom::Scale(1.0) })),
        (Key::Plus, viewer::Msg::ZoomBy { factor: 1.25, fitted }),
        (Key::Equals, viewer::Msg::ZoomBy { factor: 1.25, fitted }),
        (Key::Minus, viewer::Msg::ZoomBy { factor: 0.8, fitted }),
        (Key::C, viewer::Msg::Compare),
    ]
}

/// While sorting: the right arrow or P keeps, the left arrow or X bins, the up
/// arrow or F makes a favourite, the down arrow, Backspace or Ctrl+Z goes back and Esc stops. Stars, labels, turning,
/// zoom and compare work as ever.
fn sorting(library: &Library, fitted: f32, ui: &egui::Ui) -> Vec<Msg> {
    use crate::app::library::edit::Msg as Edit;
    use crate::app::library::sorting::Msg as Sort;
    let back = ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Z));
    // WHY: one choice a frame, so two keys at once do not sort two photos
    let chosen = SORTING.into_iter().find(|(key, _)| pressed(ui, *key)).map(|(_, msg)| msg);
    let chosen = chosen.or_else(|| back.then_some(Sort::Back));
    let mut picked: Vec<Msg> = chosen.map(Msg::from).into_iter().collect();
    picked.extend(marks(ui).chain(turning(ui)).map(|edit| Edit::Apply(edit).into()));
    let now = ui.input(|input| input.time);
    let looking = [Key::Z, Key::Plus, Key::Equals, Key::Minus, Key::C];
    let looks = viewing(library, now, fitted).into_iter().filter(|(key, _)| looking.contains(key));
    picked.extend(looks.filter(|(key, _)| pressed(ui, *key)).map(|(_, msg)| msg.into()));
    picked
}

/// The keys that sort a photo, go back or stop.
const SORTING: [(Key, sorting::Msg); 10] = {
    use sorting::{Choice, Msg as Sort};
    [
        (Key::ArrowRight, Sort::Choose(Choice::Keep)),
        (Key::P, Sort::Choose(Choice::Keep)),
        (Key::ArrowLeft, Sort::Choose(Choice::Bin)),
        (Key::X, Sort::Choose(Choice::Bin)),
        (Key::Delete, Sort::Choose(Choice::Bin)),
        (Key::ArrowUp, Sort::Choose(Choice::Favourite)),
        (Key::F, Sort::Choose(Choice::Favourite)),
        (Key::ArrowDown, Sort::Back),
        (Key::Backspace, Sort::Back),
        (Key::Escape, Sort::Stop),
    ]
};

/// E opens and closes the edit panel. With a brush in hand, Enter applies
/// the crop and Esc puts the brush down instead of leaving the viewer.
fn retouching(library: &Library, ui: &egui::Ui) -> Vec<Msg> {
    use crate::app::library::retouch::{Brush, Msg as Retouch};
    let mut picked = Vec::new();
    if pressed(ui, Key::E) {
        picked.push(Retouch::Panel(!library.retouch.open).into());
    }
    let Some(brush) = library.retouch.brush else { return picked };
    let consume = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    if consume(Key::Escape) {
        picked.push(Retouch::Brush(None).into());
    }
    if brush == Brush::Crop && consume(Key::Enter) {
        picked.push(Retouch::ApplyCrop.into());
    }
    picked
}
