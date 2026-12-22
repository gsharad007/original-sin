//! What surrounds the photos: the panels on either side, and whether
//! thumbnails fill their squares or show the whole photo.

pub(crate) use super::tabs::{About, Kit, Section};
use super::{Cmd, Library};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    /// The collections down the left.
    pub collections: bool,
    /// The info panel on the right.
    pub info: bool,
    /// Thumbnails show the whole photo rather than fill their square.
    pub whole: bool,
    /// What the list of collections holds.
    pub section: Section,
    /// What the foot of the info panel says.
    pub about: About,
    /// Which edits the edit panel shows.
    pub kit: Kit,
}

impl Default for Looks {
    fn default() -> Self {
        let (section, about, kit) = (Section::default(), About::default(), Kit::default());
        Self { collections: true, info: true, whole: false, section, about, kit }
    }
}

/// Turning one part on or off, or going to a panel's tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Collections,
    Info,
    Whole,
    Section(Section),
    About(About),
    Kit(Kit),
}

impl Looks {
    /// The parts that are on, as the settings keep them.
    #[must_use]
    pub fn to_text(self) -> String {
        let parts = [(self.collections, "collections"), (self.info, "info"), (self.whole, "whole")];
        let on = parts.into_iter().filter_map(|(on, name)| on.then_some(name));
        let tabs = [self.section.name(), self.about.name(), self.kit.name()];
        on.chain(tabs).collect::<Vec<_>>().join(" ")
    }

    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let on = |name| text.split(' ').any(|part| part == name);
        let (section, about, kit) = (Section::among(text), About::among(text), Kit::among(text));
        let (collections, info, whole) = (on("collections"), on("info"), on("whole"));
        Self { collections, info, whole, section, about, kit }
    }

    const fn turn(&mut self, msg: Msg) {
        match msg {
            Msg::Collections => self.collections = !self.collections,
            Msg::Info => self.info = !self.info,
            Msg::Whole => self.whole = !self.whole,
            Msg::Section(section) => self.section = section,
            Msg::About(about) => self.about = about,
            Msg::Kit(kit) => self.kit = kit,
        }
    }
}

impl Library {
    pub(super) fn look(&mut self, msg: Msg) -> Vec<Cmd> {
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
        for msg in [Msg::Collections, Msg::Info, Msg::Whole].into_iter().chain(tabs) {
            drop(library.look(msg));
        }
        assert_eq!(library.looks.to_text(), "whole Tags Rights Lens");
        for looks in [library.looks, Looks::default()] {
            assert_eq!(Looks::from_text(&looks.to_text()), looks);
        }
    }
}
