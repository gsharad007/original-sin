//! Paths in the order of their folders, told apart without taking them to
//! pieces.

use std::cmp::Ordering;
use std::path::Path;

/// A path below the library, ordered as [`Path`] orders it: what is in a
/// folder comes before what is in one whose name goes on from there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct InFolders<'a>(&'a [u8]);

impl<'a> InFolders<'a> {
    pub(super) fn of(path: &'a Path) -> Self {
        Self(path.as_os_str().as_encoded_bytes())
    }
}

impl Ord for InFolders<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        let apart = self.0.iter().zip(other.0).find(|(one, other)| one != other);
        apart.map_or_else(
            || self.0.len().cmp(&other.0.len()),
            |(&one, &other)| (!is_between(one), one).cmp(&(!is_between(other), other)),
        )
    }
}

impl PartialOrd for InFolders<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Whether the byte stands between a folder and what is in it.
fn is_between(byte: u8) -> bool {
    std::path::is_separator(char::from(byte))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn paths_are_ordered_as_their_folders_are(
            one in "[ab./-]{1,2}(/[ab -]{1,2}){0,3}", other in "[ab-]{1,2}(/[ab -]{1,2}){0,3}",
        ) {
            let [one, other] = [&one, &other].map(|path| path.trim_matches(['.', '/']));
            prop_assume!(!one.contains("//") && !one.contains("/./"));
            let (one, other) = (Path::new(one), Path::new(other));
            prop_assert_eq!(InFolders::of(one).cmp(&InFolders::of(other)), one.cmp(other));
        }
    }

    #[test]
    fn a_folder_comes_before_one_whose_name_goes_on_from_it() {
        let order =
            |one, other| InFolders::of(Path::new(one)).cmp(&InFolders::of(Path::new(other)));
        assert_eq!(order("a/b.jpg", "a-b/a.jpg"), Ordering::Less);
        assert_eq!(order("a", "a/b"), Ordering::Less);
        assert_eq!(order("b/a", "a/b"), Ordering::Greater);
        assert_eq!(order("a/b", "a/b"), Ordering::Equal);
    }
}
