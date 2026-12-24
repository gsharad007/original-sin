//! How alike photos must be to be shown together.

use sin_core::VisualHash;

/// How alike photos must be to be shown together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Likeness {
    /// Only files that hold the same picture.
    Exact,
    /// Also pictures that hardly differ, as when saved again.
    Close,
    /// Also pictures that look alike, and one scene shot again.
    #[default]
    Usual,
    /// Also pictures that are only much like each other.
    Loose,
}

impl Likeness {
    /// Every likeness, the strictest first.
    pub const ALL: [Self; 4] = [Self::Exact, Self::Close, Self::Usual, Self::Loose];

    /// The most bits the hashes of two pictures may differ in; none when
    /// looks do not count.
    pub(crate) const fn distance(self) -> Option<u32> {
        match self {
            Self::Exact => None,
            Self::Close => Some(2),
            Self::Usual => Some(VisualHash::LOOKALIKE_MAX_DISTANCE),
            Self::Loose => Some(10),
        }
    }

    /// What it is called in the settings.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Close => "close",
            Self::Usual => "usual",
            Self::Loose => "loose",
        }
    }

    /// The likeness called this; the usual one if none is.
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|likeness| likeness.key() == key).unwrap_or_default()
    }

    /// Whether one scene shot again counts.
    #[must_use]
    pub const fn takes_scenes(self) -> bool {
        matches!(self, Self::Usual | Self::Loose)
    }
}
