//! Captions that fill in each photo's own details: `{people} in {place}`.

use crate::entry::{Entry, PlaceName};
use crate::when::days_text;

/// The words a caption may hold in place of a photo's own details.
pub const TOKENS: [&str; 6] = ["{people}", "{place}", "{date}", "{camera}", "{name}", "{caption}"];

/// Whether a text holds any of the words to fill in.
#[must_use]
pub fn is_pattern(text: &str) -> bool {
    TOKENS.iter().any(|token| text.contains(token))
}

/// The text with the photo's own details filled in. What is not known goes
/// together with the words that lead to it, so that `{people} in {place}`
/// is only the people of a photo with no place.
#[must_use]
pub fn filled(text: &str, entry: &Entry) -> String {
    let (mut filling, mut rest) = (Filling::default(), text);
    while let Some((lead, token, after)) = next(rest) {
        filling.add(lead, own(token, entry));
        rest = after;
    }
    let tail = if filling.cut { rest.trim_start_matches([',', ' ']) } else { rest };
    format!("{}{tail}", filling.said).trim().to_owned()
}

/// A caption filled in so far.
#[derive(Default)]
struct Filling {
    said: String,
    /// Whether it began with something not known, so that the words that
    /// would go on from that go too.
    cut: bool,
}

impl Filling {
    fn add(&mut self, lead: &str, own: Option<String>) {
        let Some(own) = own else {
            self.cut = self.said.is_empty();
            return;
        };
        self.said.extend([if self.cut { "" } else { lead }, &own]);
        self.cut = false;
    }
}

/// The text up to the first word to fill in, that word, and the rest.
fn next(text: &str) -> Option<(&str, &'static str, &str)> {
    let found = TOKENS.iter().filter_map(|token| Some((text.find(token)?, *token)));
    let (at, token) = found.min_by_key(|(at, _)| *at)?;
    Some((text.get(..at)?, token, text.get(at + token.len()..)?))
}

fn own(token: &str, entry: &Entry) -> Option<String> {
    match token {
        "{people}" => joined(entry),
        "{place}" => entry.place_name.as_deref().map(PlaceName::label),
        "{date}" => entry.days().map(days_text),
        "{camera}" => entry.camera_name().map(str::to_owned),
        "{name}" => entry.path().file_stem().map(|stem| stem.to_string_lossy().into_owned()),
        _ => entry.caption().map(str::to_owned),
    }
}

/// `Ada, Bo and Cy`, in the order they are named on the photo.
fn joined(entry: &Entry) -> Option<String> {
    let mut names: Vec<&str> = entry.meta.people.iter().map(|face| face.name.as_str()).collect();
    names.dedup();
    let last = names.pop()?;
    Some(if names.is_empty() {
        last.to_owned()
    } else {
        format!("{} and {last}", names.join(", "))
    })
}

#[cfg(test)]
mod tests;
