//! Whether quick or fine is wanted, for each step where one costs the other:
//! a place on a slider for each.

use sin_output::export::Effort;

use super::{Cmd, Library};

/// The finest place on the slider for editing; the quickest is nought.
pub(crate) const FINEST: u8 = 4;
/// The place for the smallest copies; the quickest is nought.
pub(crate) const SMALLEST: u8 = 2;

/// A place on each slider, up to [`FINEST`] and [`SMALLEST`].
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
        Self { editing: 1, copies: 1 }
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

    /// How long to take over a copy.
    #[must_use]
    pub const fn effort(self) -> Effort {
        match self.copies {
            0 => Effort::Quick,
            1 => Effort::Balanced,
            _ => Effort::Small,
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
        let places: Vec<Option<u8>> = text.split(' ').map(|text| text.parse().ok()).collect();
        match places[..] {
            [Some(editing @ ..=FINEST), Some(copies @ ..=SMALLEST)] => Self { editing, copies },
            _ => Self::default(),
        }
    }
}

impl Library {
    pub(super) fn set_pace(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Editing(place) => self.pace.editing = place.min(FINEST),
            Msg::Copies(place) => self.pace.copies = place.min(SMALLEST),
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_place_leaves_twice_the_time_of_the_one_before_it() {
        let millis = |editing| Pace { editing, ..Pace::default() }.draft_millis();
        let all = [0, 1, 2, 3, 4].map(millis);
        assert_eq!(all, [Some(16), Some(33), Some(66), Some(130), None]);
    }

    #[test]
    fn a_place_is_kept_and_a_quicker_one_leaves_less_time() {
        let mut library = Library::default();
        let quickest = library.pace.draft_millis();
        assert_eq!(library.set_pace(Msg::Editing(0)), []);
        assert!(library.pace.draft_millis() < quickest);
        drop(library.set_pace(Msg::Editing(FINEST + 1)));
        assert_eq!((library.pace.editing, library.pace.draft_millis()), (FINEST, None));
        assert_eq!(library.pace.effort(), Effort::default());
        drop(library.set_pace(Msg::Copies(FINEST)));
        assert_eq!(library.export_options("x".into()).effort, Effort::Small);
        assert_eq!(Pace::from_text(&library.pace.to_text()), library.pace);
        for text in ["", "9 1", "1 3", "1", "1 2 3", "x y"] {
            assert_eq!(Pace::from_text(text), Pace::default(), "{text}");
        }
    }
}
