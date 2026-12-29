//! What becomes of files that someone put in a bin: they never stand for a
//! photo, and are never copied unasked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{Verdicts, by_content};
use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::verdict::{Doubt, Verdict};

type Files<'a> = BTreeMap<ContentHash, &'a Facts>;

/// The photos of a library in use, and those in a phone's bin or tucked
/// away, by all they hold.
pub(super) struct Held<'a> {
    pub kept: Files<'a>,
    pub aside: Files<'a>,
}

impl<'a> Held<'a> {
    pub(super) fn of((kept, aside): (&[&'a Facts], &[&'a Facts])) -> Self {
        Self { kept: by_content(kept), aside: by_content(aside) }
    }

    /// The verdicts on the Takeout's files that the library holds, if only
    /// in a bin or tucked away, and the files left.
    pub(super) fn settle<'t>(
        &self,
        files: Vec<&'t Facts>,
        verdicts: &mut Verdicts<'t>,
    ) -> Vec<&'t Facts> {
        let mut rest = Vec::new();
        for facts in files {
            match self.verdict(facts) {
                Some(verdict) => drop(verdicts.insert(facts.path(), verdict)),
                None => rest.push(facts),
            }
        }
        rest
    }

    fn verdict(&self, facts: &Facts) -> Option<Verdict> {
        let (kept, aside) = (self.kept.get(&facts.content), self.aside.get(&facts.content));
        let by = kept.or_else(|| aside.filter(|_| facts.is_trashed()));
        if let Some(by) = by {
            return Some(Verdict::Covered { by: by.path.clone() });
        }
        aside.map(|by| only_aside(by))
    }
}

/// The verdict on a file the library holds only where it does not show it.
fn only_aside(by: &Facts) -> Verdict {
    let is_binned = by.name_before_trash().is_some();
    let doubt = if is_binned { Doubt::BinnedHere } else { Doubt::TuckedAway };
    Verdict::Review { doubt, candidates: vec![by.path.clone()] }
}

/// The verdict on a file in a bin that would else have got this one, with
/// the photos of the library it may be.
pub(super) fn doubted(verdict: Verdict) -> Verdict {
    let candidates = match verdict {
        Verdict::Review { candidates, .. } => candidates,
        _ => vec![],
    };
    Verdict::Review { doubt: Doubt::BinnedThere, candidates }
}

/// The files that a Takeout holds only in a bin: no other of the same bytes
/// is in use there.
#[must_use]
pub fn only_trashed(takeout: &[Facts]) -> BTreeSet<&Path> {
    let in_use = takeout.iter().filter(|facts| !facts.is_trashed());
    let in_use: BTreeSet<ContentHash> = in_use.map(|facts| facts.content).collect();
    let trashed = takeout.iter().filter(|facts| facts.is_trashed());
    trashed.filter(|facts| !in_use.contains(&facts.content)).map(Facts::path).collect()
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use super::*;
    use crate::facts::{Google, MediaKind};
    use crate::hash::VisualHash;
    use crate::judge::judge;
    use crate::moment::LocalSecond;
    use crate::shape::Dimensions;

    fn photo(path: &str, label: u8) -> Facts {
        Facts::bare(path.into(), MediaKind::Photo, ContentHash::from_bytes([label; 32]))
    }

    fn binned(facts: Facts) -> Facts {
        Facts { google: Some(Box::new(Google { is_trashed: true, ..Google::default() })), ..facts }
    }

    /// Photos of one shot differ in their bytes.
    fn shot(facts: Facts) -> Facts {
        Facts {
            local: Some(LocalSecond::from_unix(9)),
            bytes: 1000,
            shape: Dimensions::try_new(40, 30),
            visual: Some(VisualHash::from_bits(7)),
            ..facts
        }
    }

    fn judged(library: &[Facts], takeout: &[Facts]) -> Vec<Verdict> {
        judge(library, takeout).into_iter().map(|judgement| judgement.verdict).collect()
    }

    fn review(doubt: Doubt, candidates: &[&str]) -> Verdict {
        Verdict::Review { doubt, candidates: candidates.iter().map(Into::into).collect() }
    }

    fn covered(by: &str) -> Verdict {
        Verdict::Covered { by: by.into() }
    }

    const HERE: &str = "2025/.trashed-1744119046-a.jpg";

    #[test]
    fn a_photo_the_library_holds_only_in_a_bin_is_offered() {
        let good = photo("Photos from 2025/a.jpg", 1);
        let only = [photo(HERE, 1)];
        assert_eq!(judged(&only, from_ref(&good)), [review(Doubt::BinnedHere, &[HERE])]);
        let both = [photo(HERE, 1), photo("2025/b.jpg", 1)];
        assert_eq!(judged(&both, &[good]), [covered("2025/b.jpg")]);
        let alike = shot(photo("Photos from 2025/a.jpg", 2));
        assert_eq!(judged(&[shot(photo(HERE, 1))], &[alike]), [Verdict::Import]);
    }

    #[test]
    fn a_photo_the_library_holds_but_does_not_show_is_offered() {
        for aside in [".picasaoriginals/a.jpg", "old.zip/a.jpg", ".original-sin/replaced/a.jpg"] {
            let (only, theirs) = ([photo(aside, 1)], photo("a.jpg", 1));
            assert_eq!(judged(&only, from_ref(&theirs)), [review(Doubt::TuckedAway, &[aside])]);
            assert_eq!(judged(&only, &[binned(theirs.clone())]), [covered(aside)]);
            let both = [photo(aside, 1), photo("2025/b.jpg", 1)];
            assert_eq!(judged(&both, &[theirs]), [covered("2025/b.jpg")]);
            let alike = judged(&[shot(photo(aside, 1))], &[shot(photo("a.jpg", 2))]);
            assert_eq!(alike, [Verdict::Import]);
        }
    }

    #[test]
    fn a_photo_in_a_bin_is_never_brought_unasked() {
        let theirs = binned(photo("Trash/a.jpg", 1));
        assert_eq!(judged(&[], from_ref(&theirs)), [review(Doubt::BinnedThere, &[])]);
        assert_eq!(judged(&[photo("a.jpg", 1)], from_ref(&theirs)), [covered("a.jpg")]);
        assert_eq!(judged(&[photo(HERE, 1)], &[theirs]), [covered(HERE)]);
    }

    #[test]
    fn a_photo_in_a_bin_is_shown_beside_the_one_here_of_its_shot() {
        let theirs = shot(binned(photo("Trash/a.jpg", 1)));
        let same = shot(photo("mine.jpg", 2));
        let expected = [review(Doubt::BinnedThere, &["mine.jpg"])];
        assert_eq!(judged(from_ref(&same), from_ref(&theirs)), expected);
        let larger = Facts { shape: Dimensions::try_new(400, 300), ..theirs.clone() };
        assert_eq!(judged(from_ref(&same), &[larger]), expected);
        let unlike = Facts { visual: Some(VisualHash::from_bits(u64::MAX)), ..theirs.clone() };
        assert_eq!(judged(from_ref(&same), &[unlike]), expected, "of one moment");
        let later = Facts { local: None, visual: None, ..theirs.clone() };
        assert_eq!(judged(from_ref(&same), &[later]), [review(Doubt::BinnedThere, &[])]);
        let other = shot(photo("Photos from 2025/b.jpg", 3));
        let beside = judged(&[same], &[theirs, other]);
        assert_eq!(beside[1], review(Doubt::Same, &["mine.jpg"]), "one in a bin claims nothing");
    }

    #[test]
    fn a_file_in_use_stands_for_its_copies_in_a_bin() {
        let takeout = [binned(photo("a.jpg", 1)), photo("Photos from 2025/long.jpg", 1)];
        let of = "Photos from 2025/long.jpg".into();
        assert_eq!(judged(&[], &takeout), [Verdict::Redundant { of }, Verdict::Import]);
        let trashed = binned(photo("Trash/c.jpg", 2));
        let all = [&takeout[..], &[trashed, photo("d.jpg", 3)]].concat();
        assert_eq!(only_trashed(&all), BTreeSet::from([Path::new("Trash/c.jpg")]));
    }
}
