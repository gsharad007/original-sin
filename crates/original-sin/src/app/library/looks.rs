//! What surrounds the photos: the panels on either side, and whether
//! thumbnails fill their squares or show the whole photo.

use super::{Cmd, Library};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    /// The collections down the left.
    pub collections: bool,
    /// The info panel on the right.
    pub info: bool,
    /// Thumbnails show the whole photo rather than fill their square.
    pub whole: bool,
}

impl Default for Looks {
    fn default() -> Self {
        Self { collections: true, info: true, whole: false }
    }
}

/// Each turns one part on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Collections,
    Info,
    Whole,
}

impl Looks {
    /// The parts that are on, as the settings keep them.
    #[must_use]
    pub fn to_text(self) -> String {
        let parts = [(self.collections, "collections"), (self.info, "info"), (self.whole, "whole")];
        let on: Vec<&str> = parts.into_iter().filter_map(|(on, name)| on.then_some(name)).collect();
        on.join(" ")
    }

    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let on = |name| text.split(' ').any(|part| part == name);
        Self { collections: on("collections"), info: on("info"), whole: on("whole") }
    }

    const fn turn(&mut self, msg: Msg) {
        let part = match msg {
            Msg::Collections => &mut self.collections,
            Msg::Info => &mut self.info,
            Msg::Whole => &mut self.whole,
        };
        *part = !*part;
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
        assert_eq!(library.looks, Looks { collections: true, info: true, whole: false });
        for msg in [Msg::Collections, Msg::Info, Msg::Whole] {
            drop(library.look(msg));
        }
        assert_eq!(library.looks, Looks { collections: false, info: false, whole: true });
        assert_eq!(library.looks.to_text(), "whole");
        for looks in [library.looks, Looks::default()] {
            assert_eq!(Looks::from_text(&looks.to_text()), looks);
        }
    }
}
