//! The tabs of the side panels, each with a place of its own that never
//! moves: what the collections list, what is said of a photo, and the
//! groups of edits.

macro_rules! tabs {
    ($(#[$doc:meta])* $name:ident: $first:ident $(, $rest:ident)* $(,)?) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name { #[default] $first $(, $rest)* }

        impl $name {
            pub const ALL: &'static [Self] = &[Self::$first $(, Self::$rest)*];

            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    Self::$first => stringify!($first),
                    $(Self::$rest => stringify!($rest),)*
                }
            }

            /// The tab so many places on, going round at either end.
            #[must_use]
            pub fn beside(self, steps: isize) -> Self {
                let at = Self::ALL.iter().position(|&tab| tab == self).unwrap_or_default();
                let count = Self::ALL.len();
                let to = at.saturating_add(count).saturating_add_signed(steps);
                Self::ALL.iter().copied().cycle().nth(to.checked_rem(count).unwrap_or(0)).unwrap_or(self)
            }

            /// The tab named among these words, else the first.
            #[must_use]
            pub fn among(text: &str) -> Self {
                let named = |tab: &Self| text.split(' ').any(|word| word == tab.name());
                Self::ALL.iter().copied().find(named).unwrap_or_default()
            }
        }
    };
}

tabs! {
    /// What the list under the collections holds.
    Section: Timeline, Albums, Folders, Tags, People, Faces, Places, Trips, Events, Things,
    Cameras, Searches
}

tabs! {
    /// What the foot of the info panel says of the photo.
    About: Found, Camera, Place, Rights
}

tabs! {
    /// Which edits the edit panel shows.
    Kit: Fix, Colour, Hues, Detail, Lens, Curve, Areas, Effects, Presets
}
