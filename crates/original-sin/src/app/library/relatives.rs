//! When someone was born and who their relatives are, asked in a dialog and
//! kept with the library.

use sin_catalog::Relatives;

use super::{Cmd, Library};

/// Whose relatives are asked for, and what is typed so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relating {
    pub name: String,
    pub typed: Relatives,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Ask(String),
    Type(Relatives),
    Confirm,
    Cancel,
}

impl Relating {
    /// Why what is typed will not do, if it will not.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        let born = self.typed.born.trim();
        let understood = born.is_empty() || sin_catalog::when::said(born).is_some();
        (!understood).then(|| {
            format!("\u{201c}{born}\u{201d} is not a date such as 1987-06-14, June 1987 or 1987.")
        })
    }

    /// Those named of whom there are no photos, who may be misspelt.
    #[must_use]
    pub fn unseen(&self, library: &Library) -> Vec<&str> {
        let Relatives { parents, partners, children, .. } = &self.typed;
        let named = [parents, partners, children].into_iter().flat_map(|names| names.split(','));
        let people = &library.overview.people;
        let seen = |name: &str| people.iter().any(|(known, _)| known == name);
        named.map(str::trim).filter(|name| !name.is_empty() && !seen(name)).collect()
    }
}

impl Library {
    pub(super) fn relate(&mut self, msg: Msg) -> Vec<Cmd> {
        let now = self.relating.take();
        self.relating = match msg {
            Msg::Ask(name) => Some(Relating { typed: self.catalog.albums.relatives(&name), name }),
            Msg::Type(typed) => now.map(|relating| Relating { typed, ..relating }),
            Msg::Confirm => return self.relate_as_typed(now),
            Msg::Cancel => None,
        };
        Vec::new()
    }

    /// Keeps what is typed, or the dialog if that will not do.
    fn relate_as_typed(&mut self, relating: Option<Relating>) -> Vec<Cmd> {
        let Some(relating) = relating else { return Vec::new() };
        if relating.problem().is_none() {
            return self.change_albums(|albums| albums.relate(&relating.name, &relating.typed));
        }
        self.relating = Some(relating);
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
