//! New keys for a command: what each key pressed for it means, and which
//! other commands would lose theirs.

use crate::app::App;
use crate::app::keymap::{Keymap, Msg, clash};
use crate::view::commands::{self, Command};

/// What a key says while a command waits for new ones: Enter keeps those
/// pressed, Backspace forgets them or, with none, leaves the command
/// without any, and Esc changes nothing.
pub(super) fn heard(app: &App, key: String) -> Option<Msg> {
    let (id, heard) = app.changing.as_ref()?.listening.as_ref()?;
    match key.as_str() {
        "Esc" => Some(Msg::Listen(None)),
        "Backspace" if heard.is_empty() => Some(Msg::Give(vec![(id.clone(), Vec::new())])),
        "Backspace" => Some(Msg::Again),
        "Enter" => (!heard.is_empty()).then(|| given(&app.keymap, id, heard)),
        _ => Some(Msg::Heard(key)),
    }
}

/// Gives the command the keys, and takes them from those that had them.
fn given(keymap: &Keymap, id: &str, keys: &str) -> Msg {
    let losing = takes_from(keymap, id, keys).into_iter().map(|other| {
        let left = other.keys(keymap).into_iter().filter(|has| !clash(has, keys));
        (other.id.to_owned(), left.map(str::to_owned).collect())
    });
    Msg::Give(losing.chain([(id.to_owned(), vec![keys.to_owned()])]).collect())
}

/// The commands that these keys, given to the one with this id, stand in
/// the way of.
pub(in crate::view) fn takes_from(keymap: &Keymap, id: &str, keys: &str) -> Vec<&'static Command> {
    let Some((place, _)) = commands::all().find(|(_, command)| command.id == id) else {
        return Vec::new();
    };
    let others =
        commands::all().filter(|(other, command)| command.id != id && place.clashes(*other));
    let has = |command: &Command| command.keys(keymap).into_iter().any(|has| clash(has, keys));
    others.map(|(_, command)| command).filter(|command| has(command)).collect()
}
