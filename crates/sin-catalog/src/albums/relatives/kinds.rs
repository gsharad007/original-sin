//! Each kind of relative, by the way there through parents, children and
//! partners.

use std::collections::BTreeSet;

use super::{Albums, Names, listed};

/// From someone to a relative of theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Up,
    Down,
    Beside,
}

/// A kind of relative, by its row in [`KINDS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Relation(usize);

/// What each kind of relative is called in a search, and the way there.
const KINDS: [(&[&str], &[Step]); 9] = [
    (&["parents", "parent"], &[Step::Up]),
    (&["children", "child", "kids"], &[Step::Down]),
    (&["partner", "partners"], &[Step::Beside]),
    (&["siblings", "sibling"], &[Step::Up, Step::Down]),
    (&["grandparents", "grandparent"], &[Step::Up, Step::Up]),
    (&["grandchildren", "grandchild", "grandkids"], &[Step::Down, Step::Down]),
    (&["aunts", "uncles", "aunt", "uncle"], &[Step::Up, Step::Up, Step::Down]),
    (&["nieces", "nephews", "niece", "nephew"], &[Step::Up, Step::Down, Step::Down]),
    (&["cousins", "cousin"], &[Step::Up, Step::Up, Step::Down, Step::Down]),
];

/// The relatives shown beside those typed, and their word in [`KINDS`].
const FOLLOWING: [(&str, &str); 3] = [
    ("Brothers and sisters", "siblings"),
    ("Grandparents", "grandparents"),
    ("Grandchildren", "grandchildren"),
];

impl Relation {
    /// The kind of relative this word names; `family` is every kind, and
    /// the person too.
    pub(crate) fn named(word: &str) -> Option<Self> {
        let known = KINDS.iter().position(|(words, _)| words.contains(&word));
        known.or_else(|| (word == "family").then_some(KINDS.len())).map(Self)
    }
}

impl Albums {
    /// The relatives one step from someone.
    pub(super) fn beside(&self, name: &str, step: Step) -> Names {
        let known = self.people.get(name).cloned().unwrap_or_default();
        match step {
            Step::Up => known.parents,
            Step::Beside => known.partners,
            Step::Down => self.children(name),
        }
    }

    fn children(&self, name: &str) -> Names {
        let own = self.people.iter().filter(|(_, other)| other.parents.contains(name));
        own.map(|(child, _)| child.clone()).collect()
    }

    /// Those at the end of the way from someone who are not met before it.
    fn along(&self, name: &str, way: &[Step]) -> Names {
        let mut met = Names::from([name.to_owned()]);
        let mut here = met.clone();
        for step in way {
            here = here.iter().flat_map(|one| self.beside(one, *step)).collect();
            here = here.difference(&met).cloned().collect();
            met.extend(here.iter().cloned());
        }
        here
    }

    fn related(&self, name: &str, Relation(kind): Relation) -> Names {
        let way = KINDS.get(kind).map(|(_, way)| self.along(name, way));
        way.unwrap_or_else(|| {
            let every = KINDS.iter().flat_map(|(_, way)| self.along(name, way));
            every.chain([name.to_owned()]).collect()
        })
    }

    /// The relatives of this kind of everyone whose name has `word` in it.
    pub(crate) fn relatives_of(&self, relation: Relation, word: &str) -> Names {
        let named = self.known().filter(|name| name.to_lowercase().contains(word));
        let named: BTreeSet<&String> = named.collect();
        named.into_iter().flat_map(|name| self.related(name, relation)).collect()
    }

    /// Everyone the library knows anything of, some more than once.
    pub(crate) fn known(&self) -> impl Iterator<Item = &String> {
        self.people.iter().flat_map(|(name, someone)| {
            std::iter::once(name).chain(&someone.parents).chain(&someone.partners)
        })
    }

    /// The brothers and sisters, the grandparents and the grandchildren of
    /// the person of this name, who follow from what is kept.
    #[must_use]
    pub fn follows(&self, name: &str) -> Vec<(&'static str, String)> {
        let found = FOLLOWING.into_iter().filter_map(|(label, word)| {
            let names = self.related(name, Relation::named(word)?);
            (!names.is_empty()).then(|| (label, listed(&names)))
        });
        found.collect()
    }
}
