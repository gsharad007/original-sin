//! Whether quick or fine is wanted, for each step where one costs the other:
//! a place on a slider for each.

use super::{Cmd, Library};

/// The finest place on a slider; the quickest is nought.
pub(crate) const FINEST: u8 = 4;

/// A place on each slider, up to [`FINEST`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// Whether a photo keeps up with a slider moved, or stays sharp.
    pub editing: u8,
    /// Whether copies are made quickly, or as small as they can be at the
    /// quality asked for.
    pub copies: u8,
}

impl Default for Pace {
    fn default() -> Self {
        Self { editing: 1, copies: 2 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Editing(u8),
    Copies(u8),
}

impl Pace {
    /// How many milliseconds drawing the photo may take while a slider
    /// moves, if it need not be all there at once.
    #[must_use]
    pub const fn draft_millis(self) -> Option<u32> {
        match self.editing {
            0 => Some(16),
            1 => Some(33),
            2 => Some(66),
            3 => Some(130),
            _ => None,
        }
    }

    /// The places, as the settings keep them.
    #[must_use]
    pub fn to_text(self) -> String {
        format!("{} {}", self.editing, self.copies)
    }

    /// The places kept, or those there are to begin with.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let place = |text: &str| text.parse().ok().filter(|place| *place <= FINEST);
        let places: Vec<Option<u8>> = text.split(' ').map(place).collect();
        match places[..] {
            [Some(editing), Some(copies)] => Self { editing, copies },
            _ => Self::default(),
        }
    }
}

impl Library {
    pub(super) fn set_pace(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Editing(place) => self.pace.editing = place.min(FINEST),
            Msg::Copies(place) => self.pace.copies = place.min(FINEST),
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_kept_and_a_quicker_one_leaves_less_time() {
        let mut library = Library::default();
        let quickest = library.pace.draft_millis();
        assert_eq!(library.set_pace(Msg::Editing(0)), []);
        assert!(library.pace.draft_millis() < quickest);
        drop(library.set_pace(Msg::Editing(FINEST + 1)));
        assert_eq!((library.pace.editing, library.pace.draft_millis()), (FINEST, None));
        drop(library.set_pace(Msg::Copies(1)));
        assert_eq!(Pace::from_text(&library.pace.to_text()), library.pace);
        for text in ["", "9 1", "1", "1 2 3", "x y"] {
            assert_eq!(Pace::from_text(text), Pace::default(), "{text}");
        }
    }
}
