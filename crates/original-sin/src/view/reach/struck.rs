//! A key as it went down, and what it can act on.

use eframe::egui::{Context, Event, Key, Memory, Modifiers, RawInput};

/// Where keys are answered: the window as last drawn, and what is told of
/// the pointer in their stead.
pub(super) struct Desk<'a> {
    pub ctx: &'a Context,
    pub input: &'a mut RawInput,
}

#[derive(Clone, Copy)]
pub(super) struct Struck {
    pub key: Key,
    pub modifiers: Modifiers,
    pub repeat: bool,
}

impl Struck {
    pub(super) const fn of(event: &Event) -> Option<Self> {
        match *event {
            Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                Some(Self { key, modifiers, repeat })
            }
            _ => None,
        }
    }

    /// Whether it is this key and no other with it.
    pub(super) fn bare(self, key: Key) -> bool {
        self.key == key && self.modifiers.is_none()
    }

    /// Whether it was struck alone or with Shift.
    pub(super) const fn plain(self) -> bool {
        !self.modifiers.command && !self.modifiers.alt
    }

    /// The letter it types, if it types one.
    pub(super) fn letter(self) -> Option<char> {
        let name = Some(self.key.name()).filter(|name| name.len() == 1 && !self.modifiers.command);
        let letter = name?.chars().next().filter(char::is_ascii_alphabetic);
        letter.map(|letter| letter.to_ascii_lowercase())
    }
}

/// Esc in a field leaves the field, and nothing more.
pub(super) fn leave_field(ctx: &Context, input: &mut RawInput) {
    let over = ctx.any_popup_open() || ctx.memory(|m| m.top_modal_layer().is_some());
    let leaves = |event: &Event| Struck::of(event).is_some_and(|key| key.bare(Key::Escape));
    let left = !over && input.events.iter().any(leaves);
    let Some(field) = ctx.memory(Memory::focused).filter(|_| left) else { return };
    input.events.retain(|event| !leaves(event));
    ctx.memory_mut(|memory| memory.surrender_focus(field));
}
