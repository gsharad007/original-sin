//! People by name, their relatives, birthdays and how old they were:
//! `Ana when she was 5`, `Bo's children`, `Ana's birthday`.

use std::collections::BTreeSet;

use time::Date;

use super::periods::{months_on, of_days};
use super::words::number;
use super::{Known, Phrase, longest, quoted};
use crate::when::Days;

/// What someone's relatives are called, and what a search calls them.
const RELATIONS: [(&[&str], &str); 10] = [
    (&["children", "child", "kids", "kid", "son", "sons", "daughter", "daughters"], "children:"),
    (&["parents", "mother", "father", "mum", "mom", "dad"], "parents:"),
    (&["siblings", "brother", "brothers", "sister", "sisters"], "siblings:"),
    (&["partner", "husband", "wife", "girlfriend", "boyfriend"], "partner:"),
    (&["grandparents", "grandmother", "grandfather", "grandma", "grandpa"], "grandparents:"),
    (&["grandchildren", "grandson", "granddaughter", "grandkids"], "grandchildren:"),
    (&["cousin", "cousins"], "cousins:"),
    (&["aunt", "aunts", "uncle", "uncles"], "aunts:"),
    (&["niece", "nieces", "nephew", "nephews"], "nieces:"),
    (&["family", "relatives"], "family:"),
];

/// A stretch of life, in months.
const STAGES: [(&[&str], (i32, i32)); 5] = [
    (&["born"], (0, 0)),
    (&["baby"], (0, 17)),
    (&["toddler"], (12, 47)),
    (&["child", "kid", "little", "small", "young"], (24, 155)),
    (&["teenager", "teen"], (156, 239)),
];

/// Words that lead from a name to an age.
const LEADING: [&str; 5] = ["when", "aged", "age", "at", "as"];
/// What else may stand between the two.
const BETWEEN: [&str; 10] =
    ["he", "she", "they", "was", "were", "a", "an", "about", "turned", "the"];
/// What an age is counted in.
const UNITS: [&str; 6] = ["years", "year", "months", "month", "old", "yo"];

/// Someone named in a question.
struct Someone<'a> {
    /// In small letters.
    name: &'a str,
    known: &'a Known<'a>,
}

/// Someone named, and what is asked of them.
pub(super) fn phrase(words: &[&str], known: &Known<'_>) -> Option<Phrase> {
    relatives_of(words, known).or_else(|| named(words, known))
}

fn named(words: &[&str], known: &Known<'_>) -> Option<Phrase> {
    let when = usize::from(words.first() == Some(&"when"));
    let (count, name) = person(words.get(when..)?, known)?;
    let rest = words.get(when + count..).unwrap_or_default();
    let someone = Someone { name: &name, known };
    let more = someone.owned(rest).or_else(|| someone.aged(rest, when > 0));
    let alone = || (when == 0).then(|| Phrase::new(0, someone.shown()));
    more.or_else(alone).map(|phrase| phrase.after(count + when))
}

/// The person the words start with, by the name they go by here or a first
/// name. The name comes back in small letters.
fn person(words: &[&str], known: &Known<'_>) -> Option<(usize, String)> {
    let shown = known.overview.people.iter().map(|(name, _)| name);
    let names: BTreeSet<&String> = shown.chain(known.albums.known()).collect();
    let whole = longest(words, names.iter().copied());
    let whole = whole.map(|(count, name)| (count, name.to_lowercase()));
    whole.or_else(|| Some((1, first_name(words.first()?, &names)?)))
}

/// The full name of the only one with this first name, or the first name
/// that several have.
fn first_name(word: &str, names: &BTreeSet<&String>) -> Option<String> {
    let goes_by = |name: &&&String| name.to_lowercase().split_whitespace().next() == Some(word);
    let mut found = names.iter().filter(goes_by);
    let one = found.next().filter(|_| word.len() > 1)?;
    Some(if found.next().is_some() { word.to_owned() } else { one.to_lowercase() })
}

/// What a search calls the relatives of this word.
fn relation(word: Option<&&str>) -> Option<&'static str> {
    let kind = RELATIONS.iter().find(|(words, _)| word.is_some_and(|word| words.contains(word)));
    kind.map(|(_, search)| *search)
}

/// `children of Bo`.
fn relatives_of(words: &[&str], known: &Known<'_>) -> Option<Phrase> {
    let kind = relation(words.first()).filter(|_| words.get(1) == Some(&"of"))?;
    let (count, name) = person(words.get(2..)?, known)?;
    Some(Phrase::new(count + 2, quoted(kind, &name)).sure())
}

impl Someone<'_> {
    /// The search for photos of them.
    fn shown(&self) -> String {
        quoted("@", self.name)
    }

    /// What is asked, by the days they may have been born on.
    fn by_birth(&self, count: usize, search: impl FnOnce(Days) -> Option<String>) -> Phrase {
        let found = self.known.albums.born(self.name).and_then(search);
        let unborn = found.is_none().then(|| self.name.to_owned());
        let search = found.unwrap_or_else(|| self.shown());
        Phrase { unborn, ..Phrase::new(count, search).sure() }
    }

    /// `'s children`, `'s birthday`, `'s 5th birthday`.
    fn owned(&self, words: &[&str]) -> Option<Phrase> {
        let ["'s", rest @ ..] = words else { return None };
        let related = |kind| Phrase::new(2, quoted(kind, self.name)).sure();
        relation(rest.first()).map(related).or_else(|| self.birthday(rest))
    }

    fn birthday(&self, words: &[&str]) -> Option<Phrase> {
        match *words {
            ["birthday" | "birthdays", ..] => Some(self.by_birth(2, each_year)),
            [many, "birthday", ..] => {
                let years = number(many)?;
                Some(self.by_birth(3, |born| on_turning(born, years)))
            }
            _ => None,
        }
    }

    /// `when she was 5`, `at 6 months`, `as a baby`: photos of them then.
    fn aged(&self, words: &[&str], led: bool) -> Option<Phrase> {
        let between = |word: &&&str| LEADING.contains(word) || BETWEEN.contains(word);
        let before = words.iter().take_while(between).count();
        let led = led || words.iter().take(before).any(|word| LEADING.contains(word));
        let (count, months) = age(words.get(before..)?).filter(|_| led)?;
        let days = |born| Some(format!("{} {}", self.shown(), of_days(then(born, months))));
        Some(self.by_birth(before + count, days))
    }
}

/// The day, if it is known.
fn the_day((from, to): Days) -> Option<Date> {
    (from == to).then_some(from)
}

/// Every birthday of someone born then.
fn each_year(born: Days) -> Option<String> {
    let born = the_day(born)?;
    Some(format!("month:{} day:{}", u8::from(born.month()), born.day()))
}

/// The birthday that made someone born then so many years old.
fn on_turning(born: Days, years: i32) -> Option<String> {
    let day = months_on(the_day(born)?, years * 12);
    Some(of_days((day, day)))
}

/// An age in whole months, from the first to the last, and how many words
/// say it.
fn age(words: &[&str]) -> Option<(usize, (i32, i32))> {
    let first = words.first()?;
    let stage = STAGES.iter().find(|(names, _)| names.contains(first));
    stage.map(|(_, months)| (1, *months)).or_else(|| counted(first, words))
}

fn counted(first: &str, words: &[&str]) -> Option<(usize, (i32, i32))> {
    let many = number(first).filter(|many| *many < 130)?;
    let units = words.iter().skip(1).take_while(|word| UNITS.contains(word)).count();
    let months = matches!(words.get(1), Some(&("months" | "month")));
    Some((1 + units, if months { (many, many) } else { (many * 12, many * 12 + 11) }))
}

/// The days on which someone born on one of these may have been so old.
fn then((first, last): Days, (from, to): (i32, i32)) -> Days {
    let end = months_on(last, to + 1);
    (months_on(first, from), end.previous_day().unwrap_or(end))
}
