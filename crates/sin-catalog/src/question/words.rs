//! The words a question is made of that name nothing.

use super::Wants;

/// How a question starts, and what that makes it after. The first word is
/// read alone if nothing follows here that the text goes on with.
const OPENINGS: [(&[&str], Wants); 24] = [
    (&["how", "many"], Wants::Count),
    (&["how", "often"], Wants::Count),
    (&["when", "did"], Wants::When),
    (&["when", "was"], Wants::When),
    (&["when", "were"], Wants::When),
    (&["what", "day"], Wants::When),
    (&["what", "year"], Wants::When),
    (&["where", "did"], Wants::Where),
    (&["where", "was"], Wants::Where),
    (&["where", "were"], Wants::Where),
    (&["which", "places"], Wants::Where),
    (&["which", "people"], Wants::Who),
    (&["who"], Wants::Who),
    (&["show", "me"], Wants::Photos),
    (&["find", "me"], Wants::Photos),
    (&["photos"], Wants::Photos),
    (&["photo"], Wants::Photos),
    (&["pictures"], Wants::Photos),
    (&["pics"], Wants::Photos),
    (&["images"], Wants::Photos),
    (&["what", "photos"], Wants::Photos),
    (&["all", "photos"], Wants::Photos),
    (&["all", "pictures"], Wants::Photos),
    (&["my", "photos"], Wants::Photos),
];

/// What takes away what comes next.
pub(super) const NEGATING: [&str; 5] = ["without", "not", "no", "except", "excluding"];

/// Words that only hold a question together.
const FILLING: &[&str] = &[
    "a", "all", "an", "and", "any", "are", "at", "been", "by", "came", "camera", "did", "do",
    "during", "else", "every", "find", "first", "for", "from", "go", "had", "has", "have", "he",
    "her", "him", "i", "image", "images", "in", "is", "it", "last", "latest", "me", "most", "my",
    "of", "on", "our", "photo", "photos", "pics", "picture", "pictures", "please", "see", "shot",
    "shots", "show", "showing", "she", "some", "take", "taken", "that", "the", "them", "there",
    "they", "to", "together", "took", "us", "visit", "was", "we", "went", "were", "when", "where",
    "which", "who", "with", "you", "'s",
];

/// Words that say what a photo is, and the search for that.
const MEANING: [(&[&str], &str); 11] = [
    (&["video", "videos", "movie", "movies", "clip", "clips", "films"], "is:video"),
    (&["favourite", "favourites", "favorite", "favorites", "loved"], "is:fav"),
    (&["best", "good", "great", "top"], "(is:fav OR is:picked OR rating>=4)"),
    (&["blurry", "blurred"], "is:blurry"),
    (&["rejected", "rejects"], "is:rejected"),
    (&["edited"], "is:edited"),
    (&["raw", "raws"], "is:raw"),
    (&["people", "person", "anyone", "anybody", "someone", "faces"], "is:people"),
    (&["untagged"], "-is:tagged"),
    (&["undated"], "-is:dated"),
    (&["or"], "OR"),
];

/// The words of a text: those that name something in small letters and
/// without the marks around them, filters and quoted words as they stand.
pub(super) fn parted(text: &str) -> Vec<String> {
    let mut quoted = false;
    let apart = |c: char| {
        quoted ^= c == '"';
        c.is_whitespace() && !quoted
    };
    text.split(apart).flat_map(plain).filter(|word| !word.is_empty()).collect()
}

/// Whether a word has a meaning of its own in a search.
fn is_filter(word: &str) -> bool {
    let marks = ['"', ':', '#', '@', '<', '>', '=', '(', ')'];
    word == "OR" || word.starts_with('-') || word.contains(marks)
}

/// A word that names something, as this reads it: `Ana's` is Ana and what
/// is hers.
fn plain(word: &str) -> Vec<String> {
    if is_filter(word) {
        return vec![word.to_owned()];
    }
    let word = word.to_lowercase().replace('\u{2019}', "'");
    let word = word.trim_matches([',', '.', '?', '!', ';']);
    let owner = word.strip_suffix("'s").map(|name| vec![name.to_owned(), "'s".to_owned()]);
    owner.unwrap_or_else(|| vec![word.to_owned()])
}

/// How many words the start of the question takes, and what it is after.
/// None are taken when nothing would be left to ask of.
pub(super) fn opening(words: &[&str]) -> (usize, Wants) {
    let opens = |(start, _): &&(&[&str], Wants)| words.starts_with(start);
    let opening = OPENINGS.iter().find(opens).map(|(start, wants)| (start.len(), *wants));
    opening.filter(|(count, _)| *count < words.len()).unwrap_or_default()
}

/// What a word that starts no phrase searches for; nothing if it only
/// holds the question together. One that names nothing is kept `bare`, or
/// finds just one of them too.
pub(super) fn alone(word: &str, bare: bool) -> String {
    if FILLING.contains(&word) || NEGATING.contains(&word) {
        return String::new();
    }
    let bare = bare || is_filter(word);
    let meant = MEANING.iter().find(|(words, _)| words.contains(&word));
    let own = || if bare { word.to_owned() } else { any_number(word) };
    meant.map_or_else(own, |(_, search)| (*search).to_owned())
}

/// The word, or the word for just one of them: `dogs` finds a dog.
fn any_number(word: &str) -> String {
    one_of(word).map_or_else(|| word.to_owned(), |one| format!("({word} OR {one})"))
}

fn one_of(word: &str) -> Option<String> {
    let stem = |end| word.strip_suffix(end).filter(|stem: &&str| stem.len() > 1);
    let hissing = |stem: &&str| ["ch", "sh", "x", "ss"].iter().any(|end| stem.ends_with(end));
    if let Some(stem) = stem("ies") {
        return Some(format!("{stem}y"));
    }
    let one = stem("es").filter(hissing).or_else(|| stem("s"));
    one.filter(|one| !one.ends_with(['s', 'u', 'i'])).map(str::to_owned)
}

/// The number a word says, if it is one.
pub(super) fn number(word: &str) -> Option<i32> {
    const SAID: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    let said = SAID.iter().position(|said| *said == word).and_then(|n| i32::try_from(n).ok());
    let digits = || word.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']).parse().ok();
    said.or_else(digits).filter(|number| (0..=9999).contains(number))
}
