//! How keys are written for reading, and the menus' buttons of commands.

use std::borrow::Cow;

use eframe::egui::{self, Button};

use super::{Command, Hint};
use crate::app::Msg;
use crate::app::library::Library;
use crate::view::keys;
use crate::view::library::muted;

const SIGNS: [(&str, &str); 4] =
    [("Left", "\u{23f4}"), ("Right", "\u{23f5}"), ("Up", "\u{23f6}"), ("Down", "\u{23f7}")];

/// The keys as they are read: arrows as arrows, and Ctrl by its name on a
/// Mac.
pub(crate) fn shown(keys: &str) -> String {
    let words: Vec<String> = keys.split(' ').map(one).collect();
    words.join(" ")
}

fn one(key: &str) -> String {
    let (with, name) = key.rsplit_once('+').filter(|(_, name)| !name.is_empty()).unzip();
    let name = name.unwrap_or(key);
    let sign = SIGNS.into_iter().find(|(word, _)| *word == name).map_or(name, |(_, sign)| sign);
    let with = with.map(|with| format!("{with}+")).unwrap_or_default();
    let with = if cfg!(target_os = "macos") { with.replace("Ctrl", "Cmd") } else { with };
    format!("{with}{sign}")
}

/// What the command does, and what it fetches the first time and where it
/// runs.
fn hint(command: Command) -> Option<Cow<'static, str>> {
    match command.hint {
        Hint::None => None,
        Hint::Says(what) => Some(Cow::Borrowed(what)),
        Hint::Fetches(what, megabytes) => Some(Cow::Owned(format!(
            "{what} The first time, it downloads {megabytes} MB from GitHub. Your photos \
                never leave this computer."
        ))),
    }
}

/// A menu's button for a command, with its key beside its name.
fn button(command: Command, library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let key = keys::key_of(ui, command.id);
    let button = Button::new(command.name);
    let shown = ui.add(if key.is_empty() { button } else { button.right_text(muted(key)) });
    let shown = match hint(command) {
        Some(hint) => shown.on_hover_text(hint),
        None => shown,
    };
    if shown.clicked() { command.msgs(library) } else { Vec::new() }
}

/// The buttons of these commands, and what was clicked.
pub(crate) fn buttons(commands: &[Command], library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    commands.iter().flat_map(|command| button(*command, library, ui)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_for_reading() {
        assert_eq!(shown("G A"), "G A");
        assert_eq!(shown("Shift+Left"), "Shift+\u{23f4}");
        assert_eq!(shown("+"), "+");
    }
}
