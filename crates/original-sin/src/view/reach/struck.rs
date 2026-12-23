//! A key as it went down, and what it can act on.

use eframe::egui::{Context, Event, Key, Memory, Modifiers, RawInput};

/// Where keys are answered: the window as last drawn, and what is told of
/// the pointer in their stead.
pub(super) struct Desk<'a> {
    pub ctx: &'a Context,
    pub input: &'a mut RawInput,
}

#[derive(Clone, Copy)]
pub(crate) struct Struck {
    pub key: Key,
    pub modifiers: Modifiers,
    pub repeat: bool,
}

impl Struck {
    pub(crate) fn of(event: &Event) -> Option<Self> {
        match *event {
            Event::Key { key, physical_key, pressed: true, repeat, modifiers } => {
                Some(Self { key: meant(key, physical_key), modifiers, repeat })
            }
            _ => None,
        }
    }

    /// Whether it is this key and no other with it.
    pub(super) fn bare(self, key: Key) -> bool {
        self.key == key && self.modifiers.is_none()
    }

    /// Whether it was struck alone or with Shift.
    pub(crate) const fn plain(self) -> bool {
        !self.modifiers.command && !self.modifiers.alt
    }

    /// Whether it says something even where words are typed.
    pub(crate) fn is_chord(self) -> bool {
        let numbered = self.key.name().strip_prefix('F').is_some_and(|rest| !rest.is_empty());
        self.modifiers.command || self.modifiers.alt || numbered
    }

    /// Its name as settings have it, such as `Ctrl+Shift+Z`.
    pub(crate) fn name(self) -> String {
        let name = named(self.key);
        // WHY: another key on one keyboard is this one with Shift on the next
        let shifted = self.modifiers.shift && !SHIFTED.contains(&name);
        let held = [(self.modifiers.command, "Ctrl+"), (self.modifiers.alt, "Alt+")];
        let held = held.into_iter().chain([(shifted, "Shift+")]);
        held.filter(|(down, _)| *down).map(|(_, held)| held).chain([name]).collect()
    }

    /// The letter it types, if it types one.
    pub(super) fn letter(self) -> Option<char> {
        let name = Some(self.key.name()).filter(|name| name.len() == 1 && !self.modifiers.command);
        let letter = name?.chars().next().filter(char::is_ascii_alphabetic);
        letter.map(|letter| letter.to_ascii_lowercase())
    }
}

/// The signs that need Shift on some keyboards.
const SHIFTED: [&str; 12] = ["?", "!", "+", "=", ":", ";", "/", "|", "{", "}", "[", "]"];

/// A key's sign if it has one of its own, else its name.
fn named(key: Key) -> &'static str {
    match key {
        Key::Escape => "Esc",
        Key::Delete => "Del",
        Key::Quote => "'",
        Key::Minus => "-",
        _ if key.symbol_or_name().is_ascii() => key.symbol_or_name(),
        _ => key.name(),
    }
}

/// The key as pressed: with Shift, a number is still that number where its
/// sign is a key that has a name.
fn meant(key: Key, physical: Option<Key>) -> Key {
    if key == Key::Exclamationmark && physical == Some(Key::Num1) { Key::Num1 } else { key }
}

/// Esc in a field or a panel leaves it, and nothing more; whether it did.
pub(super) fn leave_field(ctx: &Context, input: &mut RawInput) -> bool {
    let over = ctx.any_popup_open() || ctx.memory(|m| m.top_modal_layer().is_some());
    let leaves = |event: &Event| Struck::of(event).is_some_and(|key| key.bare(Key::Escape));
    let left = !over && input.events.iter().any(leaves);
    let Some(field) = ctx.memory(Memory::focused).filter(|_| left) else { return false };
    input.events.retain(|event| !leaves(event));
    ctx.memory_mut(|memory| memory.surrender_focus(field));
    true
}
