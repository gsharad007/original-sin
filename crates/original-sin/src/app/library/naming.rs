//! Giving an album, a keyword or a person another name, everywhere at once,
//! and a keyword other words to be found by.

use sin_catalog::{Collection, Tag};

use super::family::Shared;
use super::history::Step;
use super::{Cmd, Library};

/// What is given another name, by its name now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Album(String),
    Keyword(Tag),
    Person(String),
    /// A keyword's other words.
    Words(Tag),
}

/// What is being named, and what is typed so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    pub what: What,
    pub typed: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Ask(What),
    Type(String),
    Confirm,
    Cancel,
}

impl Naming {
    /// Why what is typed will not do, if it will not.
    #[must_use]
    pub fn problem(&self, library: &Library) -> Option<String> {
        let typed = self.typed.trim();
        match &self.what {
            What::Words(_) => None,
            _ if typed.trim_matches(['/', ' ']).is_empty() => Some("Type a name.".to_owned()),
            What::Album(from) => taken(library, from, typed),
            _ => None,
        }
    }
}

fn taken(library: &Library, from: &str, to: &str) -> Option<String> {
    let taken = library.catalog.albums.clone().rename(from, to).is_none();
    taken.then(|| format!("There is already an album \u{201c}{to}\u{201d}."))
}

impl Library {
    pub(super) fn naming(&mut self, msg: Msg) -> Vec<Cmd> {
        let now = self.naming.take();
        self.naming = match msg {
            Msg::Ask(what) => Some(Naming { typed: self.named_now(&what), what }),
            Msg::Type(typed) => now.map(|naming| Naming { typed, ..naming }),
            Msg::Confirm => return self.name_as_typed(now),
            Msg::Cancel => None,
        };
        Vec::new()
    }

    fn named_now(&self, what: &What) -> String {
        match what {
            What::Album(name) | What::Person(name) => name.clone(),
            What::Keyword(tag) => tag.as_str().to_owned(),
            What::Words(tag) => self.catalog.albums.synonyms_of(tag).collect::<Vec<_>>().join(", "),
        }
    }

    /// Names it, or keeps the dialog if what is typed will not do.
    fn name_as_typed(&mut self, naming: Option<Naming>) -> Vec<Cmd> {
        let Some(naming) = naming else { return Vec::new() };
        if naming.problem(self).is_none() {
            return self.name(naming.what, naming.typed.trim());
        }
        self.naming = Some(naming);
        Vec::new()
    }

    fn name(&mut self, what: What, typed: &str) -> Vec<Cmd> {
        match what {
            What::Album(from) => self.rename_album(&from, typed),
            What::Person(from) => self.rename_person(&from, typed),
            What::Keyword(from) => self.rename_keyword(&from, typed),
            What::Words(tag) => self.change_albums(|albums| albums.set_synonyms(&tag, typed)),
        }
    }

    /// Renames an album and those within it, which stay shared with whom
    /// they were.
    fn rename_album(&mut self, from: &str, to: &str) -> Vec<Cmd> {
        let before = self.catalog.albums.clone();
        let Some(renamed) = self.catalog.albums.rename(from, to) else { return Vec::new() };
        let shares = self.share_renamed(&renamed);
        let shown = |old: &String| self.collection == Collection::Album(old.clone());
        if let Some((_, new)) = renamed.iter().find(|(old, _)| shown(old)) {
            self.collection = Collection::Album(new.clone());
        }
        self.remember(Step::albums(before, shares))
    }

    /// Shares each renamed album under its new name, giving how each was
    /// shared.
    fn share_renamed(&mut self, renamed: &[(String, String)]) -> Vec<Shared> {
        let shared = renamed.iter().map(|(old, new)| (old, new, self.shares.get(old).cloned()));
        let shared: Vec<_> = shared.filter(|(.., share)| share.is_some()).collect();
        let stopped = shared.iter().map(|(old, ..)| ((*old).clone(), None));
        let shared_again = shared.iter().map(|(_, new, share)| ((*new).clone(), share.clone()));
        stopped.chain(shared_again).map(|change| self.share_as(change)).collect()
    }

    fn rename_keyword(&mut self, from: &Tag, to: &str) -> Vec<Cmd> {
        let Some(to) = Tag::parse(to) else { return Vec::new() };
        let before = self.catalog.albums.clone();
        self.catalog.albums.rename_keyword(from, &to);
        let metas = self.catalog.rename_keyword(from, &to);
        if let Some(shown) = self.shown_as(from, &to) {
            self.collection = Collection::Tag(shown);
        }
        self.remember(Step { metas, ..Step::albums(before, Vec::new()) })
    }

    /// The keyword on show, if it is `from` or within it, once that is
    /// called `to`.
    fn shown_as(&self, from: &Tag, to: &Tag) -> Option<Tag> {
        let Collection::Tag(shown) = &self.collection else { return None };
        shown.renamed(from, to)
    }

    fn rename_person(&mut self, from: &str, to: &str) -> Vec<Cmd> {
        let before = self.catalog.albums.clone();
        self.catalog.albums.rename_person(from, to);
        let metas = self.catalog.rename_person(from, to);
        if self.collection == Collection::Person(from.to_owned()) {
            self.collection = Collection::Person(to.to_owned());
        }
        self.remember(Step { metas, ..Step::albums(before, Vec::new()) })
    }
}

#[cfg(test)]
mod tests;
