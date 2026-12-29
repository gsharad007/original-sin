//! What the rest of the view asks of the keys: whether a command was asked
//! for, and what its keys are.

use eframe::egui::{Key, Ui};

use super::{Struck, Taken, board, keymap};
use crate::app::Msg;
use crate::app::keymap::Keymap;
use crate::view::commands::{self, shown};
use crate::view::reach;

/// Whether the command with this id was asked for in this frame.
pub(in crate::view) fn here(ui: &Ui, id: &str) -> bool {
    ui.is_enabled() && board(ui.ctx(), |board| board.here.iter().any(|taken| taken.id == id))
}

/// What the commands asked for in this frame say, each by its id.
pub(in crate::view) fn answered<M: Into<Msg>>(
    ui: &Ui,
    answers: impl IntoIterator<Item = (&'static str, M)>,
) -> Vec<Msg> {
    let asked = answers.into_iter().filter(|(id, _)| here(ui, id));
    asked.map(|(_, msg)| msg.into()).collect()
}

/// All asked of what is on screen in this frame.
pub(in crate::view) fn all_here(ui: &Ui) -> Vec<Taken> {
    board(ui.ctx(), |board| board.here.clone())
}

fn keys<'a>(id: &str, keymap: &'a Keymap) -> Vec<&'a str> {
    commands::find(id).map(|command| command.keys(keymap)).unwrap_or_default()
}

/// Whether a key of the command with this id is held down, with Ctrl, Alt
/// and Shift as it has them.
pub(in crate::view) fn is_held(ui: &Ui, id: &str) -> bool {
    let keymap = keymap(ui.ctx());
    let keys = keys(id, &keymap);
    let named = |key: &Key, modifiers| Struck { key: *key, modifiers, repeat: false }.name();
    let down = ui.input(|input| {
        input.keys_down.iter().map(|key| named(key, input.modifiers)).collect::<Vec<_>>()
    });
    !reach::typing(ui.ctx()) && down.iter().any(|key| keys.contains(&key.as_str()))
}

/// The command's first key, for reading; nothing if it has none.
pub(in crate::view) fn key_of(ui: &Ui, id: &str) -> String {
    let keymap = keymap(ui.ctx());
    let keys = keys(id, &keymap);
    keys.first().map(|keys| shown(keys)).unwrap_or_default()
}

/// A label with the command's key after it, as in `Pick (P)`.
pub(in crate::view) fn with_key(ui: &Ui, label: &str, id: &str) -> String {
    let key = key_of(ui, id);
    if key.is_empty() { label.to_owned() } else { format!("{label} ({key})") }
}
