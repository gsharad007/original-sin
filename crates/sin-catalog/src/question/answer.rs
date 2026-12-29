//! What the photos found say to a question, in a few words.

use std::collections::BTreeMap;

use super::{Question, Wants};
use crate::catalog::Catalog;
use crate::entry::Entry;
use crate::when::{Days, days_text};

/// How many people or towns are named.
const NAMED: usize = 5;

impl Question {
    /// The answer, from the photos at these positions of the catalog that
    /// its search found; none where the photos are the answer.
    #[must_use]
    pub fn answer(&self, catalog: &Catalog, found: &[usize]) -> Option<String> {
        let found: Vec<&Entry> = found.iter().filter_map(|&at| catalog.get(at)).collect();
        match self.wants {
            Wants::Photos => None,
            Wants::Count => Some(counted(&found)),
            Wants::When => spanned(&found).or_else(|| Some("No date is known".to_owned())),
            Wants::Where => Some(most(found.iter().filter_map(|entry| town(entry)))),
            Wants::Who => Some(most(self.others(&found))),
        }
    }

    /// The people on the photos but those asked of.
    fn others<'a>(&self, found: &[&'a Entry]) -> impl Iterator<Item = &'a str> {
        let names = found.iter().flat_map(|entry| entry.meta.names());
        names.filter(|name| !self.search.contains(&name.to_lowercase()))
    }
}

fn town(entry: &Entry) -> Option<&str> {
    entry.place_name.as_ref().map(|name| name.city.as_str())
}

/// `42 photos and 3 videos`.
fn counted(found: &[&Entry]) -> String {
    let videos = found.iter().filter(|entry| entry.is_video()).count();
    match (some(found.len() - videos, "photo"), some(videos, "video")) {
        (photos, _) if videos == 0 => photos,
        (_, videos_only) if videos == found.len() => videos_only,
        (photos, videos) => format!("{photos} and {videos}"),
    }
}

fn some(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

/// `14 June 2019`, or the first and the last day.
fn spanned(found: &[&Entry]) -> Option<String> {
    let days: Vec<Days> = found.iter().filter_map(|entry| entry.days()).collect();
    let (first, last) = (days.iter().min()?, days.iter().max()?);
    let text = |days: &Days| days_text(*days);
    let both = || format!("First {}, last {}", text(first), text(last));
    Some(if first == last { text(first) } else { both() })
}

/// The names that come most often, most first: `Ana 12, Bo 3`.
fn most<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    names.for_each(|name| *counts.entry(name).or_default() += 1);
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let said = counts.iter().take(NAMED).map(|(name, count)| format!("{name} {count}"));
    let said: Vec<String> = said.collect();
    if said.is_empty() { "None is named".to_owned() } else { said.join(", ") }
}

#[cfg(test)]
mod tests;
