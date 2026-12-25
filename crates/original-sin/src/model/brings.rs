use std::collections::BTreeSet;

use sin_core::Gains;

/// What an import adds to photos, new and old, besides themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brings {
    /// Albums, new or with more photos.
    pub albums: usize,
    /// People named on photos.
    pub people: usize,
    /// Photos made favourites.
    pub favorites: usize,
    /// Photos given a date, a place or a caption they had none of.
    pub details: usize,
}

impl Brings {
    /// The counts of what is added.
    #[must_use]
    pub fn of(gains: &Gains) -> Self {
        let albums: BTreeSet<&String> = gains.values().flat_map(|e| &e.albums).collect();
        let people: BTreeSet<&String> = gains.values().flat_map(|e| &e.people).collect();
        let favorites = gains.values().filter(|extras| extras.favorite).count();
        let details = gains.values().filter(|extras| extras.has_details()).count();
        Self { albums: albums.len(), people: people.len(), favorites, details }
    }

    /// Whether anything is added.
    #[must_use]
    pub const fn any(self) -> bool {
        self.albums + self.people + self.favorites + self.details > 0
    }
}
