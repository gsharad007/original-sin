//! The pairs of photos that only their pictures can tell apart.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use sin_core::{Doubt, Facts, Judgement, Verdict};

/// Files on each side, by their paths within it.
#[derive(Default)]
pub(super) struct Chosen {
    pub library: HashSet<PathBuf>,
    pub takeout: HashSet<PathBuf>,
}

impl Chosen {
    /// The pairs of photos that would be one shot by their times and
    /// cameras, or may be by their names.
    pub(super) fn of((library, takeout): (&[Facts], &[Facts]), judgements: &[Judgement]) -> Self {
        same_moment(judgements).with(same_name((library, takeout), judgements))
    }

    fn with(mut self, other: Self) -> Self {
        self.library.extend(other.library);
        self.takeout.extend(other.takeout);
        self
    }
}

/// The Takeout's files taken at the moment of one library photo, and those
/// photos.
fn same_moment(judgements: &[Judgement]) -> Chosen {
    judgements.iter().fold(Chosen::default(), |mut chosen, judgement| {
        if let Verdict::Review { doubt, candidates } = &judgement.verdict
            && matches!(doubt, Doubt::Burst | Doubt::BinnedThere)
            && let [only] = candidates.as_slice()
        {
            chosen.library.insert(only.clone());
            chosen.takeout.insert(judgement.takeout.clone());
        }
        chosen
    })
}

/// The Takeout's new photos and those of the library called the same, where
/// one of the two does not say when it was taken, as what messengers and
/// screens save: Google may have sent it back squeezed.
fn same_name((library, takeout): (&[Facts], &[Facts]), judgements: &[Judgement]) -> Chosen {
    let new = new_by_name(takeout, judgements);
    let ours = library.iter().filter(|facts| facts.is_photo() && !new.is_empty());
    let called_same = |ours| new.get(&stem_of(ours)).into_iter().flatten();
    let pairs = ours.flat_map(|ours| called_same(ours).map(move |theirs| (ours, *theirs)));
    let unsure = pairs.filter(|(ours, theirs)| is_either_undated(ours, theirs));
    let (library, takeout) = unsure.map(|(o, t)| (o.path.clone(), t.path.clone())).unzip();
    Chosen { library, takeout }
}

fn is_either_undated(ours: &Facts, theirs: &Facts) -> bool {
    ours.moment().is_none() || theirs.moment().is_none()
}

/// The Takeout's files by their names.
type Named<'a> = HashMap<String, Vec<&'a Facts>>;

fn new_by_name<'a>(takeout: &'a [Facts], judgements: &[Judgement]) -> Named<'a> {
    let judged = takeout.iter().zip(judgements);
    let new = judged.filter(|(f, judged)| f.is_photo() && judged.verdict == Verdict::Import);
    new.fold(Named::new(), |mut new, (facts, _)| {
        new.entry(stem_of(facts)).or_default().push(facts);
        new
    })
}

fn stem_of(facts: &Facts) -> String {
    facts.path().file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, LocalSecond, MediaKind};

    use super::*;

    fn file(path: &str, taken: Option<i64>) -> Facts {
        let kind = if path.ends_with("mp4") { MediaKind::Video } else { MediaKind::Photo };
        let bare = Facts::bare(path.into(), kind, ContentHash::from_bytes([1; 32]));
        Facts { local: taken.map(LocalSecond::from_unix), ..bare }
    }

    /// How many of the two have their pictures looked at.
    fn looked_at((ours, theirs): (Facts, Facts), verdict: Verdict) -> (usize, usize) {
        let judged = Judgement { takeout: theirs.path.clone(), verdict };
        let chosen = Chosen::of((&[ours], &[theirs]), &[judged]);
        (chosen.library.len(), chosen.takeout.len())
    }

    #[test]
    fn photos_of_one_name_are_looked_at_if_either_is_undated() {
        let pair = |ours, theirs| {
            let pair = (file("2024/A.jpg", ours), file("T/a.JPG", theirs));
            looked_at(pair, Verdict::Import)
        };
        assert_eq!(pair(None, None), (1, 1));
        assert_eq!((pair(Some(5), None), pair(None, Some(5))), ((1, 1), (1, 1)));
        assert_eq!(pair(Some(5), Some(9)), (0, 0), "they were taken at other times");
    }

    #[test]
    fn only_new_photos_are_looked_at_for_their_names() {
        let pair = |ours, theirs| (file(ours, None), file(theirs, None));
        assert_eq!(looked_at(pair("a.jpg", "b.jpg"), Verdict::Import), (0, 0));
        assert_eq!(looked_at(pair("a.mp4", "a.jpg"), Verdict::Import), (0, 0));
        assert_eq!(looked_at(pair("a.jpg", "a.mp4"), Verdict::Import), (0, 0));
        let there = Verdict::Covered { by: "b.jpg".into() };
        assert_eq!(looked_at(pair("a.jpg", "a.jpg"), there), (0, 0));
    }

    #[test]
    fn a_photo_in_doubt_is_looked_at_with_the_only_one_it_may_be() {
        let pair = || (file("a.jpg", Some(5)), file("b.jpg", Some(5)));
        let doubted = |doubt, of: &[&str]| {
            let candidates = of.iter().map(PathBuf::from).collect();
            looked_at(pair(), Verdict::Review { doubt, candidates })
        };
        assert_eq!(doubted(Doubt::Burst, &["a.jpg"]), (1, 1));
        assert_eq!(doubted(Doubt::BinnedThere, &["a.jpg"]), (1, 1));
        assert_eq!(doubted(Doubt::Burst, &["a.jpg", "c.jpg"]), (0, 0));
        assert_eq!(doubted(Doubt::Recording, &["a.jpg"]), (0, 0));
    }
}
