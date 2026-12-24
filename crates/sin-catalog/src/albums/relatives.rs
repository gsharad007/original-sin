//! Who is whose child and partner, and when each was born, so that a search
//! finds the children of someone, and a photo says how old they are on it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::Albums;
use crate::when::{When, said};

mod age;
mod kinds;

pub(crate) use kinds::Relation;
use kinds::Step;

type Names = BTreeSet<String>;

/// What the library keeps of someone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Someone {
    /// When they were born, as far as is known: `1987-06-14` or `1987`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    born: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    parents: Names,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    partners: Names,
}

/// What is known of someone, as shown and typed; names have commas between.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relatives {
    /// When they were born.
    pub born: String,
    /// Whose child they are.
    pub parents: String,
    /// Whom they are, or were, with.
    pub partners: String,
    /// Whose parent they are.
    pub children: String,
}

fn names(typed: &str) -> Names {
    let names = typed.split(',').map(str::trim).filter(|name| !name.is_empty());
    names.map(str::to_owned).collect()
}

/// The names typed, but the person's own.
fn others(name: &str, typed: &str) -> Names {
    names(typed).into_iter().filter(|other| other != name).collect()
}

fn listed(names: &Names) -> String {
    names.iter().map(String::as_str).collect::<Vec<_>>().join(", ")
}

impl Albums {
    /// What is known of the person of this name.
    #[must_use]
    pub fn relatives(&self, name: &str) -> Relatives {
        let known = self.people.get(name).cloned().unwrap_or_default();
        Relatives {
            born: known.born.unwrap_or_default(),
            parents: listed(&known.parents),
            partners: listed(&known.partners),
            children: listed(&self.beside(name, Step::Down)),
        }
    }

    /// Keeps what was typed of the person of this name, and what that says
    /// of the others.
    pub fn relate(&mut self, name: &str, typed: &Relatives) {
        let typed_names = [&typed.parents, &typed.partners, &typed.children];
        let [parents, partners, children] = typed_names.map(|names| others(name, names));
        let born = said(&typed.born).and_then(When::short);
        let someone = Someone { born, parents, partners: partners.clone() };
        self.people.insert(name.to_owned(), someone);
        self.link((name, &partners), |other| &mut other.partners);
        self.link((name, &children), |other| &mut other.parents);
        self.people.retain(|_, someone| *someone != Someone::default());
    }

    /// Has everyone of `these`, and no one else, name this person.
    fn link(&mut self, (name, these): (&str, &Names), of: fn(&mut Someone) -> &mut Names) {
        for other in these {
            self.people.entry(other.clone()).or_default();
        }
        for (other, someone) in &mut self.people {
            of(someone).remove(name);
            of(someone).extend(these.contains(other).then(|| name.to_owned()));
        }
    }

    /// What is known of a person goes with them to their new name.
    pub fn rename_person(&mut self, from: &str, to: &str) {
        let renamed = |name: String| if name == from { to.to_owned() } else { name };
        let all = |names: Names| names.into_iter().map(renamed).collect();
        let known = std::mem::take(&mut self.people).into_iter();
        self.merge_people(known.map(|(name, Someone { born, parents, partners })| {
            (renamed(name), Someone { born, parents: all(parents), partners: all(partners) })
        }));
    }

    /// Takes in what is known of these people beside what already is.
    pub(super) fn merge_people(&mut self, others: impl IntoIterator<Item = (String, Someone)>) {
        for (name, other) in others {
            let someone = self.people.entry(name.clone()).or_default();
            someone.join(other);
            someone.parents.remove(&name);
            someone.partners.remove(&name);
        }
    }
}

impl Someone {
    /// Takes in what another copy says of the same person; when they were
    /// born stays as this one says.
    fn join(&mut self, other: Self) {
        self.born = self.born.take().or(other.born);
        self.parents.extend(other.parents);
        self.partners.extend(other.partners);
    }
}

#[cfg(test)]
mod tests;
