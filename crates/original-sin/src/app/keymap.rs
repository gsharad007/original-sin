//! Which keys do what: a set to start from, and the user's own over it.
//!
//! Commands are known by their ids and keys by their names, such as
//! `Ctrl+Z`; keys pressed one after another are apart by a space, `G A`.

use std::collections::BTreeMap;

use super::{App, Cmd};

mod lightroom;

/// The most keys in one sequence.
const LONGEST: usize = 3;

/// The keys to start from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scheme {
    #[default]
    Own,
    Lightroom,
}

impl Scheme {
    pub const ALL: [Self; 2] = [Self::Own, Self::Lightroom];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Own => "Original Sin",
            Self::Lightroom => "Like Lightroom",
        }
    }

    /// The keys this set gives a command, if not its usual ones.
    fn keys(self, id: &str) -> Option<&'static [&'static str]> {
        let table: &[_] = if self == Self::Lightroom { &lightroom::KEYS } else { &[] };
        table.iter().find(|(known, _)| *known == id).map(|(_, keys)| *keys)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    pub scheme: Scheme,
    /// The keys the user gave commands, by id; none for one left without.
    own: BTreeMap<String, Vec<String>>,
}

impl Keymap {
    fn set(&mut self, msg: Msg) {
        match msg {
            Msg::Give(keys) => self.own.extend(keys),
            Msg::Usual(id) => drop(self.own.remove(&id)),
            Msg::Start(scheme) => self.scheme = scheme,
            Msg::Forget => self.own.clear(),
            _ => {}
        }
    }

    /// The keys of a command, whose usual ones are given.
    #[must_use]
    pub fn keys<'a>(&'a self, id: &str, usual: &[&'static str]) -> Vec<&'a str> {
        let set = || self.scheme.keys(id).unwrap_or(usual).to_vec();
        self.own.get(id).map_or_else(set, |own| own.iter().map(String::as_str).collect())
    }

    #[must_use]
    pub fn has_own(&self) -> bool {
        !self.own.is_empty()
    }

    /// Whether the user gave this command its keys.
    #[must_use]
    pub fn is_own(&self, id: &str) -> bool {
        self.own.contains_key(id)
    }

    /// The set and the user's own keys, a line each, as the settings keep
    /// them.
    #[must_use]
    pub fn to_text(&self) -> String {
        let own = self.own.iter().map(|(id, keys)| format!("\n{id}\t{}", keys.join("\t")));
        std::iter::once(self.scheme.name().to_owned()).chain(own).collect()
    }

    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut lines = text.lines();
        let name = lines.next().unwrap_or_default();
        let scheme = Scheme::ALL.into_iter().find(|scheme| scheme.name() == name);
        Self { scheme: scheme.unwrap_or_default(), own: lines.filter_map(given).collect() }
    }
}

/// A command's id and its keys, as one line of the settings has them.
fn given(line: &str) -> Option<(String, Vec<String>)> {
    let (id, keys) = line.split_once('\t')?;
    let keys = keys.split('\t').filter(|keys| !keys.is_empty());
    Some((id.to_owned(), keys.map(str::to_owned).collect()))
}

/// The list of keys while they are being changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changing {
    pub query: String,
    /// The command to be given new keys, and those pressed for it so far.
    pub listening: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Starts changing keys, or stops.
    Change(bool),
    Search(String),
    /// Waits for the new keys of the command with this id, or no longer.
    Listen(Option<String>),
    /// A key pressed while waiting.
    Heard(String),
    /// Forgets the keys pressed so far.
    Again,
    /// Gives each command by id these keys and no others.
    Give(Vec<(String, Vec<String>)>),
    /// Gives a command back the keys of the set.
    Usual(String),
    /// Starts from this set of keys, the user's own still over it.
    Start(Scheme),
    /// Forgets the user's own keys.
    Forget,
}

impl App {
    pub(super) fn rekey(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Change(on) => self.changing = on.then(Changing::default),
            Msg::Give(_) | Msg::Usual(_) | Msg::Start(_) | Msg::Forget => self.keymap.set(msg),
            other => return self.hear(other),
        }
        self.hear(Msg::Listen(None))
    }

    fn hear(&mut self, msg: Msg) -> Vec<Cmd> {
        if let Some(changing) = &mut self.changing {
            changing.hear(msg);
        }
        Vec::new()
    }
}

impl Changing {
    fn hear(&mut self, msg: Msg) {
        match (msg, &mut self.listening) {
            (Msg::Search(query), _) => self.query = query,
            (Msg::Heard(key), Some((_, heard))) => *heard = followed(heard, &key),
            (Msg::Again, Some((_, heard))) => heard.clear(),
            (Msg::Listen(id), _) => self.listening = id.map(|id| (id, String::new())),
            _ => {}
        }
    }
}

/// A sequence with one key more, or that key alone when it is as long as
/// one can be.
fn followed(heard: &str, key: &str) -> String {
    let count = heard.split_whitespace().count();
    if count == 0 || count >= LONGEST { key.to_owned() } else { format!("{heard} {key}") }
}

/// The commands that the other set of keys is about.
#[cfg(test)]
pub(crate) fn others() -> impl Iterator<Item = &'static str> {
    lightroom::KEYS.into_iter().map(|(id, _)| id)
}

/// Whether one of two keys or sequences stands in the way of the other.
#[must_use]
pub(crate) fn clash(one: &str, other: &str) -> bool {
    let begins = |long: &str, short: &str| {
        long.strip_prefix(short).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    };
    begins(one, other) || begins(other, one)
}

#[cfg(test)]
mod tests;
