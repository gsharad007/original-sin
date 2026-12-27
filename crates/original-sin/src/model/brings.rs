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
    /// Photos rejected, as they are in Google's bin.
    pub rejected: usize,
}

impl Brings {
    /// The counts of what is added.
    #[must_use]
    pub fn of(gains: &Gains) -> Self {
        let albums: BTreeSet<&String> = gains.values().flat_map(|e| &e.albums).collect();
        let people: BTreeSet<&String> = gains.values().flat_map(|e| &e.people).collect();
        let favorites = gains.values().filter(|extras| extras.favorite).count();
        let details = gains.values().filter(|extras| extras.has_details()).count();
        let rejected = gains.values().filter(|extras| extras.is_trashed).count();
        Self { albums: albums.len(), people: people.len(), favorites, details, rejected }
    }

    /// Whether anything is added.
    #[must_use]
    pub fn any(self) -> bool {
        self != Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_of_any_kind_is_something() {
        assert!(!Brings::default().any());
        assert!(Brings { albums: 1, ..Brings::default() }.any());
        assert!(Brings { details: 1, ..Brings::default() }.any());
    }
}
