//! The finder: a key and a few letters do any action, or show any album,
//! person, place, tag or month, without looking through a menu.

use eframe::egui::{self, Align2, Id, Key, Modal, Modifiers, RichText, ScrollArea, TextEdit, vec2};

use super::commands::{self, shown};
use super::keys;
use super::library::{collections, found, muted};
use crate::app::keymap;
use crate::app::library::browse;
use crate::app::palette::{self, Palette, rank};
use crate::app::{App, Msg, Tab};
use crate::text;

const WIDTH: f32 = 520.0;
/// The most room the lines take, down the window.
const LIST: f32 = 360.0;
/// The most lines shown for what was typed.
const MOST: usize = 60;

/// One line: its name, what is at its right end, and what it does.
struct Line {
    name: String,
    aside: String,
    msgs: Vec<Msg>,
}

impl Line {
    fn new(name: impl Into<String>, aside: impl Into<String>, msg: Msg) -> Self {
        Self { name: name.into(), aside: aside.into(), msgs: vec![msg] }
    }
}

pub(super) fn show(app: &App, ui: &egui::Ui) -> Vec<Msg> {
    let Some(palette) = &app.palette else { return Vec::new() };
    let id = Id::unique("finder");
    let area = Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 70.0));
    let shown = Modal::new(id).area(area).show(ui.ctx(), |ui| {
        ui.set_width(WIDTH);
        body(app, palette, ui)
    });
    let closed = shown.should_close();
    let mut picked = shown.inner;
    picked.extend(closed.then(|| palette::Msg::Close.into()));
    picked
}

fn body(app: &App, palette: &Palette, ui: &mut egui::Ui) -> Vec<Msg> {
    let lines = lines(app, &palette.query);
    let at = palette.at.min(lines.len().saturating_sub(1));
    let changed = moved(at, lines.len(), ui).into_iter().chain(typed(palette, ui));
    let mut picked: Vec<Msg> = changed.collect();
    let done = listed(&lines, at, ui).or_else(|| entered(ui).then_some(at));
    let done = done.and_then(|at| lines.into_iter().nth(at));
    picked.extend(done.into_iter().flat_map(|line| answers(line.msgs)));
    picked
}

fn entered(ui: &egui::Ui) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
}

/// Closing the finder, and what was picked in it.
fn answers(msgs: Vec<Msg>) -> Vec<Msg> {
    let mut picked = vec![palette::Msg::Close.into()];
    // WHY: the dialogs and photos an action is about are in the library
    let stays = msgs.iter().any(|msg| matches!(msg, Msg::Tab(_) | Msg::Keys(_) | Msg::Keymap(_)));
    picked.extend((!stays).then_some(Msg::Tab(Tab::Library)));
    picked.extend(msgs);
    picked
}

/// The line the arrow keys move to.
fn moved(at: usize, count: usize, ui: &egui::Ui) -> Option<Msg> {
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    let (up, down) = (pressed(Key::ArrowUp), pressed(Key::ArrowDown));
    let last = count.saturating_sub(1);
    let next = if up { at.saturating_sub(1) } else { at + usize::from(down) };
    (up || down).then(|| palette::Msg::Pick(next.min(last)).into())
}

fn typed(palette: &Palette, ui: &mut egui::Ui) -> Option<Msg> {
    let mut query = palette.query.clone();
    let field = TextEdit::singleline(&mut query)
        .hint_text("Do or find anything")
        .font(egui::TextStyle::Heading)
        .desired_width(f32::INFINITY);
    let typed = ui.add(field);
    typed.request_focus();
    typed.changed().then(|| palette::Msg::Type(query).into())
}

/// The lines, the picked one lit; which was clicked.
fn listed(lines: &[Line], at: usize, ui: &mut egui::Ui) -> Option<usize> {
    let area = ScrollArea::vertical().max_height(LIST).min_scrolled_height(LIST);
    let shown = area.auto_shrink(false).show(ui, |ui| {
        if lines.is_empty() {
            ui.label(muted("Nothing goes by that name."));
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        let rows = lines.iter().enumerate();
        rows.filter(|(row, line)| drawn(line, *row == at, ui)).map(|(row, _)| row).last()
    });
    shown.inner
}

fn drawn(line: &Line, picked: bool, ui: &mut egui::Ui) -> bool {
    let aside = line.aside.as_str();
    let aside = if picked { RichText::new(aside) } else { muted(aside) };
    let button = egui::Button::selectable(picked, line.name.as_str()).right_text(aside);
    let row = ui.add(button.min_size(vec2(ui.available_width(), 26.0)));
    if picked {
        ui.scroll_to_rect(row.rect, None);
    }
    row.clicked()
}

/// What answers the query, best first; before anything is typed, the
/// actions alone.
fn lines(app: &App, query: &str) -> Vec<Line> {
    let mut found: Vec<(usize, Line)> =
        actions(app).filter_map(|line| ranked(line, query)).collect();
    if !query.trim().is_empty() {
        found.extend(places(app).filter_map(|line| ranked(line, query)));
        found.push((3, searching(query)));
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, line)| line).take(MOST).collect()
}

fn ranked(line: Line, query: &str) -> Option<(usize, Line)> {
    rank(&line.name, query).map(|rank| (rank, line))
}

fn actions(app: &App) -> impl Iterator<Item = Line> {
    let own = Line::new("Change the keys\u{2026}", "", keymap::Msg::Change(true).into());
    let more = found::all(&app.library).into_iter();
    let more = more.map(|(name, msgs)| Line { name, aside: String::new(), msgs });
    commanded(app).into_iter().chain([own]).chain(more)
}

/// The commands that do something now, each with its keys.
fn commanded(app: &App) -> Vec<Line> {
    let places = keys::beneath(app);
    let offered = commands::offered(&app.library, &places).map(|(command, msgs)| {
        let aside = shown(&command.keys(&app.keymap).join("  "));
        Line { name: command.name.to_owned(), aside, msgs }
    });
    offered.collect()
}

/// Every collection with a name, and how many photos it holds.
fn places(app: &App) -> impl Iterator<Item = Line> {
    let named = collections::named(&app.library).into_iter();
    named.map(|(name, kind, count, collection)| {
        let aside = format!("{kind} \u{b7} {}", text::count(count));
        Line::new(name, aside, browse::Msg::Show(collection).into())
    })
}

/// The last line: looking for what was typed in the photos themselves.
fn searching(query: &str) -> Line {
    let query = query.trim().to_owned();
    let name = format!("Search photos for \u{201c}{query}\u{201d}");
    Line::new(name, "", browse::Msg::Search(query).into())
}
