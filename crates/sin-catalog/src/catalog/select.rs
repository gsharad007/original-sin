use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::slice::ParallelSliceMut as _;

use super::folders::InFolders;
use super::{Catalog, Collection, Sort, SortKey, keep_groups_together};
use crate::entry::Entry;
use crate::map::{Placed, part_of_world};
use crate::query::Query;
use crate::spread::picked;
use crate::when::{Days, whole_month};

impl Catalog {
    /// The month each of these photos was taken in, or what is known of
    /// when it was.
    #[must_use]
    pub fn months(&self, photos: &[usize]) -> Vec<Option<Days>> {
        let month = |at: usize| self.entries.get(at)?.days().map(whole_month);
        picked(photos, |_, &at| Some(month(at)))
    }

    /// Where on the map those of these photos that have a place are.
    #[must_use]
    pub fn placed(&self, photos: &[usize]) -> Placed {
        let spot = |_, &at: &usize| Some((at, part_of_world(self.entries.get(at)?.place()?)));
        Placed::new(picked(photos, spot))
    }

    /// The entries in a collection that match the search, in the chosen order.
    pub fn select(&self, collection: &Collection, query: &Query, sort: Sort) -> Vec<usize> {
        let taken = self.taken(collection, query);
        let mut chosen = picked(&self.entries, |at, entry| taken.holds(at, entry).then_some(at));
        self.order(&mut chosen, sort);
        if let Some(groups) = self.groups(collection) {
            let ranked = *collection == Collection::Duplicates;
            keep_groups_together(&mut chosen, groups, ranked);
        }
        chosen
    }

    /// The groups a collection is made of, if it is made of groups.
    pub fn groups(&self, collection: &Collection) -> Option<&[Vec<usize>]> {
        match collection {
            Collection::Duplicates => Some(&self.copies().groups),
            Collection::Bursts => Some(self.bursts()),
            _ => None,
        }
    }

    /// The photos of a collection that names them one by one.
    pub(super) fn members(&self, collection: &Collection) -> HashSet<usize> {
        match collection {
            Collection::Paths(paths) => self.at_paths(paths.iter().map(PathBuf::as_path)),
            Collection::Album(name) => {
                self.at_paths(self.albums.members_within(name).iter().map(PathBuf::as_path))
            }
            other => self.groups(other).unwrap_or_default().iter().flatten().copied().collect(),
        }
    }

    /// The photos at these paths and their virtual copies.
    pub(super) fn at_paths<'a>(&self, paths: impl Iterator<Item = &'a Path>) -> HashSet<usize> {
        let copies = |path| self.paths.copies(path).iter().copied();
        paths.flat_map(|path| self.find(path).into_iter().chain(copies(path))).collect()
    }

    pub(super) fn order(&self, chosen: &mut [usize], sort: Sort) {
        match sort.key {
            SortKey::Date => self.order_by(chosen, Entry::moment),
            SortKey::Name => self.order_by(chosen, Entry::lowered_name),
            SortKey::Rating => self.order_by(chosen, |entry| (entry.meta.rating, entry.moment())),
            SortKey::Size => self.order_by(chosen, |entry| entry.facts.bytes),
            SortKey::Folder => self.order_by(chosen, |entry| InFolders::of(entry.path())),
        }
        if sort.descending {
            chosen.reverse();
        }
    }

    /// Sorts by what `key` gives of each photo, those alike in the
    /// catalog's order.
    fn order_by<'a, K: Ord + Send>(
        &'a self,
        chosen: &mut [usize],
        key: impl Fn(&'a Entry) -> K + Sync + Send,
    ) {
        let entry = |at: usize| self.entries.get(at);
        let mut keyed = picked(chosen, |_, &at| Some((entry(at).map(&key), at)));
        keyed.par_sort_unstable();
        chosen.iter_mut().zip(keyed).for_each(|(place, (_, at))| *place = at);
    }
}
