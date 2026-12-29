//! What surrounds the photos: the panels on either side, and whether
//! thumbnails fill their squares or show the whole photo.

pub(crate) use super::tabs::{About, Kit, Section};
use super::{Cmd, Field, Library};

/// Where marking a photo by a key leaves the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum After {
    #[default]
    Here,
    Next,
}

impl After {
    const fn other(self) -> Self {
        if matches!(self, Self::Here) { Self::Next } else { Self::Here }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    /// The collections down the left.
    pub collections: bool,
    /// The info panel on the right.
    pub info: bool,
    /// Thumbnails show the whole photo rather than fill their square.
    pub whole: bool,
    /// Whether marking a photo by a key goes on to the next.
    pub after: After,
    /// What the list of collections holds.
    pub section: Section,
    /// What the foot of the info panel says.
    pub about: About,
    /// Which edits the edit panel shows.
    pub kit: Kit,
    /// The field of the info panel that is to have the keyboard next.
    pub field: Option<Field>,
}

impl Default for Looks {
    fn default() -> Self {
        let (section, about, kit) = (Section::default(), About::default(), Kit::default());
        let (collections, info) = (true, true);
        let (whole, after) = (false, After::Here);
        Self { collections, info, whole, after, section, about, kit, field: None }
    }
}

/// Turning one part on or off, or going to a panel's tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Collections,
    Info,
    Whole,
    /// Goes on to the next photo after marking one by a key, or not.
    Advance,
    Section(Section),
    About(About),
    Kit(Kit),
    /// Shows the info panel with the keyboard in one of its fields.
    Write(Field),
    /// The field has the keyboard.
    Writing,
}

impl Looks {
    /// The parts that are on, as the settings keep them.
    #[must_use]
    pub fn to_text(self) -> String {
        let next = self.after == After::Next;
        let first = [(self.collections, "collections"), (self.info, "info")];
        let parts = first.into_iter().chain([(self.whole, "whole"), (next, "advance")]);
        let on = parts.filter_map(|(on, name)| on.then_some(name));
        let tabs = [self.section.name(), self.about.name(), self.kit.name()];
        on.chain(tabs).collect::<Vec<_>>().join(" ")
    }

    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let on = |name| text.split(' ').any(|part| part == name);
        let (section, about, kit) = (Section::among(text), About::among(text), Kit::among(text));
        let (collections, info, whole) = (on("collections"), on("info"), on("whole"));
        let after = if on("advance") { After::Next } else { After::Here };
        Self { collections, info, whole, after, section, about, kit, field: None }
    }

    const fn turn(&mut self, msg: Msg) {
        match msg {
            Msg::Advance => self.after = self.after.other(),
            Msg::Write(field) => (self.info, self.field) = (true, Some(field)),
            Msg::Writing => self.field = None,
            Msg::Collections | Msg::Info | Msg::Whole => self.switch(msg),
            tab => self.open(tab),
        }
    }

    const fn switch(&mut self, part: Msg) {
        let part = match part {
            Msg::Collections => &mut self.collections,
            Msg::Info => &mut self.info,
            _ => &mut self.whole,
        };
        *part = !*part;
    }

    const fn open(&mut self, tab: Msg) {
        match tab {
            Msg::Section(section) => self.section = section,
            Msg::About(about) => self.about = about,
            Msg::Kit(kit) => self.kit = kit,
            _ => {}
        }
    }
}

impl Library {
    pub(super) fn look(&mut self, msg: Msg) -> Vec<Cmd> {
        if matches!(msg, Msg::Write(_)) && self.retouch.open {
            self.retouch.open = false;
            self.retouch.leave_photo();
        }
        self.no_command(|library| library.looks.turn(msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_turns_on_and_off_and_is_remembered() {
        let mut library = Library::default();
        let tabs = [Msg::Section(Section::Tags), Msg::About(About::Rights), Msg::Kit(Kit::Lens)];
        for msg in [Msg::Collections, Msg::Info, Msg::Whole, Msg::Advance].into_iter().chain(tabs) {
            drop(library.look(msg));
        }
        assert_eq!(library.looks.to_text(), "whole advance Tags Rights Lens");
        for looks in [library.looks, Looks::default()] {
            assert_eq!(Looks::from_text(&looks.to_text()), looks);
        }
    }
}
