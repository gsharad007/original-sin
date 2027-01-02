//! Counting the photos of each keyword and person, which a change to a few
//! photos brings up to date from those photos alone.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use super::counts::{Tally, by_name, count, joined};
use crate::meta::{Meta, Tag};

/// Keywords or people, each with how many photos have it.
type Counted<K> = Vec<(K, usize)>;

/// How many photos have each keyword, each person or no keyword.
#[derive(Default)]
pub(super) struct Words<'a> {
    pub(super) untagged: usize,
    tags: Tally<'a>,
    people: Tally<'a>,
}

impl<'a> Words<'a> {
    pub(super) fn take(&mut self, meta: &'a Meta) {
        self.untagged += usize::from(meta.tags.is_empty());
        let tags: BTreeSet<&str> = meta.tags.iter().flat_map(Tag::and_outer).collect();
        for tag in tags {
            count(&mut self.tags, tag);
        }
        meta.names().into_iter().for_each(|name| count(&mut self.people, name));
    }

    /// The counts of some photos with those of the photos after them.
    pub(super) fn with(self, other: Self) -> Self {
        Self {
            untagged: self.untagged + other.untagged,
            tags: joined(self.tags, other.tags),
            people: joined(self.people, other.people),
        }
    }

    /// The keywords in the order the sidebar shows them, and the people by
    /// name.
    pub(super) fn finish(self) -> (Counted<Tag>, Counted<String>) {
        let tags = by_name(self.tags).into_iter();
        let mut tags: Vec<_> =
            tags.filter_map(|(tag, count)| Some((Tag::parse(&tag)?, count))).collect();
        tags.sort_by(|(one, _), (other, _)| by_segments(one, other));
        (tags, by_name(self.people))
    }
}

pub(super) fn by_segments(one: &Tag, other: &Tag) -> Ordering {
    one.segments().cmp(other.segments())
}

/// Takes the counts `before` out of the sorted ones and puts those `now`
/// in; what no photo has any more goes.
pub(super) fn replace<K>(
    counts: &mut Counted<K>,
    (before, now): (Counted<K>, Counted<K>),
    order: impl Fn(&K, &K) -> Ordering,
) {
    let more = now.into_iter().map(|(key, more)| (key, more, 0));
    let fewer = before.into_iter().map(|(key, fewer)| (key, 0, fewer));
    for (key, more, fewer) in more.chain(fewer) {
        if let Some(count) = place(counts, key, &order) {
            *count = (*count + more).saturating_sub(fewer);
        }
    }
    counts.retain(|(_, count)| *count > 0);
}

/// The count of `key` among the sorted ones, put in as none if it has none.
fn place<K>(
    counts: &mut Counted<K>,
    key: K,
    order: impl Fn(&K, &K) -> Ordering,
) -> Option<&mut usize> {
    let known = counts.binary_search_by(|(known, _)| order(known, &key));
    let at = known.unwrap_or_else(|at| {
        counts.insert(at, (key, 0));
        at
    });
    counts.get_mut(at).map(|(_, count)| count)
}
