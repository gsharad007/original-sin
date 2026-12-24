//! Reads what is typed in the search box.

use super::Rule;
use super::asked::{Day, State, Test, Text};
use super::number::compared;
use super::tokens::{Token, tokens};
use crate::meta::Label;

/// The rules the text asks for, all of which must hold.
pub(super) fn rules(text: &str) -> Vec<Rule> {
    let mut reader = Reader { tokens: tokens(text).into_iter(), depth: 0 };
    let mut rules = Vec::new();
    while let Some(more) = reader.up_to_close() {
        rules.extend(more);
    }
    rules
}

struct Reader {
    tokens: std::vec::IntoIter<Token>,
    depth: usize,
}

/// How deep brackets are followed; deeper ones are read as if not there.
const DEEPEST: usize = 40;

/// Rules being gathered, and whether the next is to join the last.
#[derive(Default)]
struct Gathered {
    rules: Vec<Rule>,
    either: bool,
}

impl Gathered {
    const fn or(&mut self) {
        self.either = !self.rules.is_empty();
    }

    fn take(&mut self, rule: Rule) {
        let last = if std::mem::take(&mut self.either) { self.rules.pop() } else { None };
        self.rules.push(match last {
            Some(last) => or(last, rule),
            None => rule,
        });
    }
}

impl Reader {
    /// Everything up to the next closing bracket or the end; none when
    /// nothing is left.
    fn up_to_close(&mut self) -> Option<Vec<Rule>> {
        let mut found = Gathered::default();
        let mut next = Some(self.tokens.next()?);
        while let Some(token) = next.filter(|token| *token != Token::Close) {
            self.read(token, &mut found);
            next = self.tokens.next();
        }
        Some(found.rules)
    }

    fn read(&mut self, token: Token, found: &mut Gathered) {
        let rule = match token {
            Token::Or => return found.or(),
            Token::Word(word) => one(&word),
            Token::Open(negated) => self.bracket(negated),
            Token::Close => None,
        };
        if let Some(rule) = rule {
            found.take(rule);
        }
    }

    fn bracket(&mut self, negated: bool) -> Option<Rule> {
        self.depth = self.depth.checked_add(1).filter(|depth| *depth <= DEEPEST)?;
        let held = self.up_to_close();
        self.depth -= 1;
        let mut held = held.unwrap_or_default();
        let rule = if held.len() > 1 { Rule::All(held) } else { held.pop()? };
        Some(rule.negated(negated))
    }
}

/// Either of two rules; a third joins the first two.
fn or(one: Rule, other: Rule) -> Rule {
    match one {
        Rule::Any(mut rules) => {
            rules.push(other);
            Rule::Any(rules)
        }
        one => Rule::Any(vec![one, other]),
    }
}

fn one(token: &str) -> Option<Rule> {
    let rest = token.strip_prefix('-').filter(|rest| !rest.is_empty());
    let body = rest.unwrap_or(token);
    let rule = shorthand(body).or_else(|| compared(body)).or_else(|| keyed(body));
    let rule = rule.unwrap_or_else(|| Rule::One(Test::Text(body.to_lowercase())));
    (!body.is_empty()).then(|| rule.negated(rest.is_some()))
}

fn shorthand(body: &str) -> Option<Rule> {
    let marks = [('#', Text::TAGS), ('@', Text::PEOPLE)];
    let (kind, word) =
        marks.into_iter().find_map(|(mark, kind)| Some((kind, body.strip_prefix(mark)?)))?;
    (!word.is_empty()).then(|| Rule::One(Test::Says(kind, word.to_lowercase())))
}

fn keyed(body: &str) -> Option<Rule> {
    let lower = body.to_lowercase();
    let (key, value) = lower.split_once(':')?;
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let says = Text::named(key).map(|kind| Test::Says(kind, value.to_owned()));
    says.or_else(|| marked(key, value)).map(Rule::One).or_else(|| dated(key, value))
}

/// A filter on how the photo is marked.
fn marked(key: &str, value: &str) -> Option<Test> {
    match key {
        "label" | "color" | "colour" => Label::parse(value).map(Test::Label),
        "is" | "has" => State::named(value).map(Test::Is),
        _ => None,
    }
}

/// Photos of a day, month or year, since or before one, or from one to
/// another: `date:2019..2021`.
fn dated(key: &str, value: &str) -> Option<Rule> {
    let day = |make: fn(String) -> Day, day: &str| Rule::One(Test::Taken(make(day.to_owned())));
    Some(match (key, value.split_once("..")) {
        ("year" | "date" | "on", Some((from, to))) => {
            Rule::All(vec![day(Day::From, from), day(Day::To, to)])
        }
        ("year" | "date" | "on", None) => day(Day::On, value),
        ("after" | "from", _) => day(Day::From, value),
        ("before" | "until", _) => day(Day::Before, value),
        _ => return None,
    })
}
