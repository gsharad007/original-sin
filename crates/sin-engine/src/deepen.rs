use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::{Facts, Judgement, Roots, Verdict};

use crate::cancel::{Cancel, Cancelled};
use crate::progress::{Phase, Progress, Report};
use crate::source::Opener;
use crate::visual::visual_hash;

pub(crate) struct Looker<'a> {
    pub cancel: &'a Cancel,
    pub report: Report<'a>,
    pub total: usize,
    pub done: AtomicUsize,
}

impl Looker<'_> {
    fn look(&self, root: &Path, files: &mut [Facts], wanted: &(dyn Fn(&Facts) -> bool + Sync)) {
        files
            .par_iter_mut()
            .filter(|f| f.is_photo() && f.visual.is_none() && wanted(f))
            .for_each_init(Opener::default, |opener, facts| {
                let skip = self.cancel.is_requested();
                facts.visual = (!skip)
                    .then(|| opener.read_all(root, &facts.path).ok())
                    .flatten()
                    .and_then(|bytes| visual_hash(&bytes));
                let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
                (self.report)(Progress { phase: Phase::Looking, done, total: self.total });
            });
    }
}

pub(crate) fn deepen(
    roots: &Roots,
    (library, takeout): (&mut [Facts], &mut [Facts]),
    judgements: Vec<Judgement>,
    looker: &Looker<'_>,
) -> Result<Vec<Judgement>, Cancelled> {
    let leftovers: BTreeSet<&Path> = judgements
        .iter()
        .filter(|j| j.verdict == Verdict::Import)
        .map(|j| j.takeout.as_path())
        .collect();
    if leftovers.is_empty() {
        return Ok(judgements);
    }
    looker.look(roots.takeout().path(), takeout, &|f| leftovers.contains(f.path()));
    looker.look(roots.library().path(), library, &|_| true);
    if looker.cancel.is_requested() {
        return Err(Cancelled);
    }
    Ok(sin_core::judge(library, takeout))
}
