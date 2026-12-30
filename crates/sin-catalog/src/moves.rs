use std::collections::BTreeSet;
use std::path::Path;

use foldhash::HashMap;

use crate::albums::key_of;
use crate::held::Held;
use crate::spread::picked;

/// The photos of an album, by path.
pub(crate) type Members = Held<BTreeSet<String>>;

/// Where photos went, for albums and what is shared of them to follow, all
/// the moves at once.
#[derive(Debug, Default)]
pub struct Moves {
    to: HashMap<String, String>,
    /// The photos of albums that have followed, before and after, by where
    /// the first are held: each step kept to be undone holds the same.
    followed: HashMap<usize, (Members, Members)>,
}

impl Moves {
    /// Moves of photos from where each was to where it is, by their paths in
    /// the library. No photo is moved twice.
    pub fn of<P: AsRef<Path> + Sync>(moves: &[(P, P)]) -> Self {
        let named =
            picked(moves, |_, (from, to)| Some((key_of(from.as_ref()), key_of(to.as_ref()))));
        Self { to: named.into_iter().collect(), followed: HashMap::default() }
    }

    /// Where the photo of this path went, if it did.
    pub(crate) fn to(&self, from: &str) -> Option<&String> {
        self.to.get(from)
    }

    /// The photos of an album, by the paths they have now.
    pub(crate) fn followed(&mut self, members: &Members) -> Members {
        let held = std::ptr::from_ref::<BTreeSet<String>>(members).addr();
        if let Some((_, followed)) = self.followed.get(&held) {
            return followed.clone();
        }
        let followed = self.follow(members);
        self.followed.insert(held, (members.clone(), followed.clone()));
        followed
    }

    fn follow(&self, members: &Members) -> Members {
        if !self.touch(members) {
            return members.clone();
        }
        let now = |from: &String| self.to(from).unwrap_or(from).clone();
        Held::from(members.iter().map(now).collect::<BTreeSet<_>>())
    }

    /// Whether any of these photos went, looking from the shorter side.
    fn touch(&self, members: &Members) -> bool {
        if members.len() < self.to.len() {
            members.iter().any(|member| self.to.contains_key(member))
        } else {
            self.to.keys().any(|from| members.contains(from))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn members(paths: &[&str]) -> Members {
        Held::from(paths.iter().map(|&path| path.to_owned()).collect::<BTreeSet<_>>())
    }

    #[test]
    fn one_set_of_photos_is_followed_once() {
        let mut moves = Moves::of(&[("a.jpg", "b.jpg"), ("b.jpg", "2024/b.jpg")]);
        let album = members(&["a.jpg", "b.jpg", "c.jpg"]);
        let now = moves.followed(&album);
        assert_eq!(now, members(&["2024/b.jpg", "b.jpg", "c.jpg"]), "each from where it was");
        assert!(std::ptr::eq(&raw const *now, &raw const *moves.followed(&album.clone())));
        let apart = members(&["c.jpg"]);
        assert!(std::ptr::eq(&raw const *apart, &raw const *moves.followed(&apart)));
    }
}
