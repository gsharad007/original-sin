//! Towns, countries and albums of the library, by name.

use super::{Phrase, longest, quoted};
use crate::catalog::Overview;

pub(super) fn phrase(words: &[&str], overview: &Overview) -> Option<Phrase> {
    album(words, overview).or_else(|| {
        let led =
            usize::from(matches!(words.first(), Some(&("in" | "at" | "near" | "from" | "to"))));
        let (count, name) = longest(words.get(led..)?, names(overview))?;
        let place = Phrase::new(count + led, quoted("place:", &name.to_lowercase()));
        Some(Phrase { sure: led > 0, ..place })
    })
}

fn names(overview: &Overview) -> impl Iterator<Item = &String> {
    let countries = overview.countries.iter();
    countries.flat_map(|country| {
        std::iter::once(&country.name).chain(country.towns.iter().map(|(town, _)| town))
    })
}

/// `album Rome`, `the Rome album`.
fn album(words: &[&str], overview: &Overview) -> Option<Phrase> {
    let after = usize::from(words.first() == Some(&"album"));
    let names = overview.albums.iter().map(|(name, _)| name);
    let (count, name) = longest(words.get(after..)?, names)?;
    let before = usize::from(after == 0 && words.get(count) == Some(&"album"));
    let found = Phrase::new(count + after + before, quoted("album:", &name.to_lowercase()));
    (after + before > 0).then(|| found.sure())
}
