//! Keys to commands. What is pressed is looked for among the commands of
//! what is on screen, the nearest first. A key that begins a sequence
//! waits for the next one, and says what can follow.

mod asked;
mod desk;
mod held;
mod hints;
mod listening;
mod places;

use std::sync::Arc;

use eframe::egui::{Context, Id, Ui};

use super::commands::Command;
use super::reach::Struck;
use crate::app::keymap::Keymap;
use crate::app::{App, Msg};
pub(super) use asked::{all_here, answered, here, is_held, key_of, with_key};
use desk::Desk;
use held::Held;
pub(super) use listening::takes_from;
pub(super) use places::beneath;

/// A command that what is on screen answers, and the keys held with it.
#[derive(Clone, Copy)]
pub(super) struct Taken {
    pub id: &'static str,
    pub shift: bool,
    pub ctrl: bool,
}

impl Taken {
    const fn by(id: &'static str, key: Struck) -> Self {
        Self { id, shift: key.modifiers.shift, ctrl: key.modifiers.command }
    }
}

/// What the keys did, between frames.
#[derive(Clone, Default)]
struct Board {
    keymap: Arc<Keymap>,
    /// The keys of a sequence so far, and when the last was pressed.
    typed: String,
    since: f64,
    held: Option<Held>,
    here: Vec<Taken>,
    /// Whether a command waits for new keys, and those pressed for it.
    listening: bool,
    heard: Vec<String>,
}

impl Board {
    /// Starts a frame; the keys that a command waited for.
    fn renew(&mut self, app: &App) -> Vec<String> {
        if *self.keymap != app.keymap {
            self.keymap = Arc::new(app.keymap.clone());
        }
        self.here.clear();
        self.listening = app.changing.as_ref().is_some_and(|c| c.listening.is_some());
        std::mem::take(&mut self.heard)
    }
}

fn board<R>(ctx: &Context, with: impl FnOnce(&mut Board) -> R) -> R {
    ctx.data_mut(|data| with(data.get_temp_mut_or_default(Id::unique("keys"))))
}

/// What the keys pressed since the last frame say.
pub(super) fn pressed(app: &App, ui: &Ui) -> Vec<Msg> {
    let heard = board(ui.ctx(), |board| board.renew(app)).into_iter();
    let heard = heard.filter_map(|key| listening::heard(app, key)).map(Msg::from);
    heard.chain(struck(app, ui)).chain(held::slid(app, ui)).collect()
}

/// What the keys say that no command waits for.
fn struck(app: &App, ui: &Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    let mut desk = Desk::new(app, ui.ctx());
    let events = ui.input_mut(|input| std::mem::take(&mut input.events));
    let kept = desk.answered(events, &mut picked);
    ui.input_mut(|input| input.events = kept);
    hints::show(&desk.places, ui);
    picked
}

/// What is left to press of the command's sequences that begin so.
fn follows<'a>(
    command: &Command,
    keymap: &'a Keymap,
    typed: &'a str,
) -> impl Iterator<Item = &'a str> {
    let keys = command.keys(keymap).into_iter();
    keys.filter_map(move |keys| keys.strip_prefix(typed)?.strip_prefix(' '))
}

pub(super) fn keymap(ctx: &Context) -> Arc<Keymap> {
    board(ctx, |board| Arc::clone(&board.keymap))
}

/// Whether a sequence was begun, and the next key belongs to it.
pub(super) fn begun(ctx: &Context) -> bool {
    board(ctx, |board| !board.typed.is_empty())
}

/// Keeps a key for the command that waits for new ones, if one does.
pub(super) fn hear(ctx: &Context, key: Struck) -> bool {
    board(ctx, |board| {
        board.heard.extend((board.listening && !key.repeat).then(|| key.name()));
        board.listening
    })
}
