//! Looks at pictures to settle what times and cameras leave in doubt.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::{Doubt, Facts, Judgement, Roots, Verdict};

use crate::cancel::{Cancel, Cancelled};
use crate::motion;
use crate::probe::fraction_in;
use crate::progress::{Phase, Progress, Report};
use crate::scan::Thoroughness;
use crate::source::Opener;
use crate::visual::{Decode, visual_hash_of};
use crate::zipped::Archives;

/// The library's files, then the Takeout's.
type Both<'a> = (&'a mut [Facts], &'a mut [Facts]);

/// Files on each side, by their paths within it.
#[derive(Default)]
struct Chosen {
    library: HashSet<PathBuf>,
    takeout: HashSet<PathBuf>,
}

/// How pictures are looked at in one scan.
pub(crate) struct Look<'a> {
    pub roots: &'a Roots,
    /// The zips of the Takeout, open.
    pub archives: &'a Archives,
    pub decode: Decode,
    pub cancel: &'a Cancel,
    pub report: Report<'a>,
}

impl Look<'_> {
    /// The verdicts on the Takeout's files, looking at as many pictures as
    /// `depth` asks.
    pub(crate) fn compare(
        &self,
        (library, takeout): Both<'_>,
        depth: Thoroughness,
    ) -> Result<Vec<Judgement>, Cancelled> {
        let mut judgements = self.confirmed((library, takeout))?;
        if depth == Thoroughness::Deep {
            judgements = self.deepened((library, takeout), judgements)?;
        }
        let met = sin_core::met_again(takeout, &judgements);
        self.see((library, takeout), (&HashSet::new(), &met))?;
        Ok(sin_core::judge_among(takeout, judgements))
    }

    /// The verdicts, having looked at the pairs of photos that would be one
    /// shot by their times and cameras: only their pictures can tell.
    fn confirmed(&self, (library, takeout): Both<'_>) -> Result<Vec<Judgement>, Cancelled> {
        let unseen = judged_seeing((library, takeout), &Chosen::default());
        let pairs = same_moment(&unseen);
        if pairs.takeout.is_empty() {
            return Ok(unseen);
        }
        self.see((library, takeout), (&pairs.library, &pairs.takeout))?;
        Ok(judged_seeing((library, takeout), &pairs))
    }

    /// The verdicts, having also looked at the whole library and at the
    /// Takeout's photos it seems not to hold.
    fn deepened(
        &self,
        (library, takeout): Both<'_>,
        judgements: Vec<Judgement>,
    ) -> Result<Vec<Judgement>, Cancelled> {
        let is_new = |j: &&Judgement| j.verdict == Verdict::Import;
        let new: HashSet<_> = judgements.iter().filter(is_new).map(|j| j.takeout.clone()).collect();
        if new.is_empty() {
            return Ok(judgements);
        }
        let all = library.iter().map(|facts| facts.path.clone()).collect();
        self.see((library, takeout), (&all, &new))?;
        Ok(sin_core::judge(library, takeout))
    }

    /// Looks at the chosen photos of each side not looked at before.
    fn see(
        &self,
        (library, takeout): Both<'_>,
        (ours, theirs): (&HashSet<PathBuf>, &HashSet<PathBuf>),
    ) -> Result<(), Cancelled> {
        let (library, takeout) = (unseen_of(library, ours), unseen_of(takeout, theirs));
        let (done, total) = (AtomicUsize::new(0), library.len() + takeout.len());
        let sides =
            [(takeout, self.roots.takeout().path()), (library, self.roots.library().path())];
        let look = |opener: &mut Opener, (facts, root): (&mut Facts, &Path)| {
            self.look_at(facts, root, opener);
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            (self.report)(Progress { phase: Phase::Looking, done, total });
        };
        for (files, root) in sides {
            let files = files.into_par_iter().map(|facts| (facts, root));
            files.for_each_init(|| Opener::of(self.archives), look);
        }
        if self.cancel.is_requested() { Err(Cancelled) } else { Ok(()) }
    }

    /// Notes what a photo looks like.
    fn look_at(&self, facts: &mut Facts, root: &Path, opener: &mut Opener) {
        if self.cancel.is_requested() {
            return;
        }
        let Ok(bytes) = opener.read_all(root, &facts.path) else { return };
        facts.visual = (self.decode)(&bytes, &facts.path).as_ref().map(visual_hash_of);
        complete(facts, &bytes);
    }
}

/// Notes what scans before version 12 did not keep: how far into its second
/// a photo was taken, the clip it holds and whether it is whole.
fn complete(facts: &mut Facts, bytes: &[u8]) {
    facts.fraction = facts.fraction.or_else(|| fraction_in(bytes));
    facts.clip = facts.clip.or_else(|| motion::clip(bytes));
    facts.cut_short |= motion::is_cut_short(bytes);
}

fn unseen_of<'a>(files: &'a mut [Facts], chosen: &HashSet<PathBuf>) -> Vec<&'a mut Facts> {
    files
        .iter_mut()
        .filter(|facts| facts.is_photo() && facts.visual.is_none() && chosen.contains(&facts.path))
        .collect()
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

/// The verdicts knowing what only the photos in `seen` look like. What an
/// earlier scan saw of the others is put aside, so that the same files
/// always get the same verdicts, and then put back to be remembered.
fn judged_seeing((library, takeout): Both<'_>, seen: &Chosen) -> Vec<Judgement> {
    let looks = (put_aside(library, &seen.library), put_aside(takeout, &seen.takeout));
    let judgements = sin_core::judge(library, takeout);
    for (facts, look) in library.iter_mut().zip(looks.0).chain(takeout.iter_mut().zip(looks.1)) {
        facts.visual = facts.visual.or(look);
    }
    judgements
}

/// Takes the looks of the files not in `seen`.
fn put_aside(files: &mut [Facts], seen: &HashSet<PathBuf>) -> Vec<Option<sin_core::VisualHash>> {
    let hide = |facts: &mut Facts| facts.visual.take_if(|_| !seen.contains(&facts.path));
    files.iter_mut().map(hide).collect()
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, MediaKind};

    use super::*;

    #[test]
    fn a_photo_looked_at_says_whether_it_is_whole_and_moves() {
        let content = ContentHash::from_bytes([1; 32]);
        let looked_at = |bytes: &[u8]| {
            let mut facts = Facts::bare("a.jpg".into(), MediaKind::Photo, content);
            complete(&mut facts, bytes);
            (facts.cut_short, facts.clip.is_some())
        };
        let (cut, clip) = ([0xFF, 0xD8, 0xFF, 0xDA, 0, 2], b"\0\0\0\x14ftypisom\0\0\x02\0isom");
        let whole = [&cut[..], &[0xFF, 0xD9]].concat();
        assert_eq!(looked_at(&cut), (true, false));
        assert_eq!(looked_at(&whole), (false, false));
        assert_eq!(looked_at(&[&whole[..], clip].concat()), (false, true));
    }
}
