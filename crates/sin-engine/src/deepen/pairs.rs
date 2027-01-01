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
