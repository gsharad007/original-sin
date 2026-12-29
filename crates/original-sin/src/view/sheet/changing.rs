//! Changing keys: every command in one list to search, each with its keys.
//! A click on one waits for new ones, and says whose they are.

use eframe::egui::{self, Button, Id, Key, Modal, Modifiers, RichText, ScrollArea, TextEdit, vec2};

use crate::app::keymap::{Changing, Keymap, Msg as Change};
use crate::app::palette::rank;
use crate::app::{App, Msg};
use crate::theme;
use crate::view::commands::{self, Command, shown};
use crate::view::keys::takes_from;
use crate::view::library::fixed::{ROW, cross};
use crate::view::library::muted;

const WIDTH: f32 = 620.0;
const LIST: f32 = 380.0;
/// Room for a command's name, its keys, and the way back to its usual
/// ones.
const NAME: f32 = 300.0;
const KEYS: f32 = 262.0;

pub(super) fn show(app: &App, ui: &egui::Ui) -> Vec<Msg> {
    let Some(changing) = &app.changing else { return Vec::new() };
    let shown = Modal::new(Id::unique("changing")).show(ui.ctx(), |ui| {
        ui.set_width(WIDTH);
        let picked = head(&app.keymap, changing, ui);
        let picked = [picked, list(&app.keymap, changing, ui)].concat();
        ui.label(says(&app.keymap, changing));
        picked
    });
    let closed = shown.should_close().then_some(Msg::Keys(true));
    shown.inner.into_iter().map(Msg::from).chain(closed).collect()
}

/// The search, which has the keyboard, and starting over.
fn head(keymap: &Keymap, changing: &Changing, ui: &mut egui::Ui) -> Vec<Change> {
    ui.horizontal(|ui| {
        let typed = search(changing, ui);
        let forget = ui.add_enabled(keymap.has_own(), Button::new("Forget all my changes"));
        let entered = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let first = found(&changing.query).first().map(|command| command.id.to_owned());
        let listen = first.filter(|_| entered).map(|id| Change::Listen(Some(id)));
        let forget = forget.clicked().then_some(Change::Forget);
        typed.into_iter().chain(listen).chain(forget).collect()
    })
    .inner
}

fn search(changing: &Changing, ui: &mut egui::Ui) -> Option<Change> {
    let (mut query, free) = (changing.query.clone(), changing.listening.is_none());
    let field = TextEdit::singleline(&mut query).hint_text("Which command?");
    let typed = ui.add_enabled(free, field.desired_width(NAME + 60.0));
    if free {
        typed.request_focus();
    }
    typed.changed().then_some(Change::Search(query))
}

/// The commands that answer the query, best first.
fn found(query: &str) -> Vec<&'static Command> {
    let ranked = |command: &'static Command| Some((rank(command.name, query)?, command));
    let mut found: Vec<_> = commands::all().filter_map(|(_, command)| ranked(command)).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, command)| command).collect()
}

fn list(keymap: &Keymap, changing: &Changing, ui: &mut egui::Ui) -> Vec<Change> {
    let found = found(&changing.query);
    let area = ScrollArea::vertical().max_height(LIST).min_scrolled_height(LIST);
    let area = area.auto_shrink(false);
    let shown = area.show_rows(ui, ROW, found.len(), |ui, range| {
        let rows = found.into_iter().skip(range.start).take(range.len());
        rows.filter_map(|command| row((keymap, changing), command, ui)).collect()
    });
    shown.inner
}

/// One command and its keys, which a click changes.
fn row(app: (&Keymap, &Changing), command: &Command, ui: &mut egui::Ui) -> Option<Change> {
    let (keymap, changing) = app;
    let waits = changing.listening.as_ref().is_some_and(|(id, _)| id == command.id);
    let button = Button::selectable(waits, command.name).min_size(vec2(NAME + KEYS, ROW));
    let keys = keys(app, command);
    let button = button.right_text(if waits { RichText::new(keys) } else { muted(keys) });
    ui.horizontal(|ui| {
        let clicked = ui.add(button).clicked();
        let usual = cross(ui, keymap.is_own(command.id), "Back to its usual keys");
        let usual = usual.then(|| Change::Usual(command.id.to_owned()));
        usual.or_else(|| clicked.then(|| Change::Listen(Some(command.id.to_owned()))))
    })
    .inner
}

/// The keys of a command, or those pressed for it so far.
fn keys((keymap, changing): (&Keymap, &Changing), command: &Command) -> String {
    match changing.listening.as_ref().filter(|(id, _)| id == command.id) {
        Some((_, heard)) if heard.is_empty() => "Press its new keys\u{2026}".to_owned(),
        Some((_, heard)) => shown(heard),
        None => shown(&command.keys(keymap).join("  ")),
    }
}

const IDLE: &str = "Click a command, or press Enter for the first, to give it other keys.";
const WAITING: &str =
    "Press a key, or a few one after another. Backspace: no keys. Esc: as it was.";
const FREE: &str = "Enter keeps them. Backspace starts again. Esc leaves it as it was.";

/// What can be done now, in one line that is always there.
fn says(keymap: &Keymap, changing: &Changing) -> RichText {
    let Some((id, heard)) = &changing.listening else { return muted(IDLE) };
    if heard.is_empty() {
        return muted(WAITING);
    }
    let losing: Vec<_> = takes_from(keymap, id, heard).iter().map(|other| other.name).collect();
    let names = losing.join(", ");
    let taken = || RichText::new(format!("Enter takes them from: {names}")).color(theme::DANGER);
    if losing.is_empty() { muted(FREE) } else { taken() }
}
