//! What each file was judged by, apart from what became of it.

use std::collections::HashMap;
use std::path::Path;

use sin_core::{Action, Doubt, Facts, Merit, SkipReason, Verdict};

use crate::scan::Scan;

type ByPath<'a, T> = HashMap<&'a Path, T>;

/// The verdict on each file of a scan, and its facts.
pub(super) struct Judged<'a> {
    verdicts: ByPath<'a, &'a Verdict>,
    takeout: ByPath<'a, &'a Facts>,
    library: ByPath<'a, &'a Facts>,
}

fn by_path(facts: &[Facts]) -> ByPath<'_, &Facts> {
    facts.iter().map(|facts| (facts.path(), facts)).collect()
}

impl<'a> Judged<'a> {
    pub(super) fn of(scan: &'a Scan) -> Self {
        let verdicts = scan.judgements.iter().map(|one| (one.takeout.as_path(), &one.verdict));
        Self {
            verdicts: verdicts.collect(),
            takeout: by_path(&scan.takeout),
            library: by_path(&scan.library),
        }
    }

    pub(super) fn verdict(&self, path: &Path) -> Option<&'a Verdict> {
        self.verdicts.get(path).copied()
    }

    /// How the file was judged, who decided, what either version has over
    /// the other, and the hashes of both.
    pub(super) fn of_file(&self, action: &Action) -> [String; 5] {
        let (Action::Copy(sin_core::CopyJob { from: path, .. })
        | Action::Skip { path, .. }
        | Action::Decide { path, .. }) = action;
        let Some(verdict) = self.verdict(path) else { return Default::default() };
        let file: Vec<_> = self.takeout.get(path.as_path()).copied().into_iter().collect();
        let related = self.related(verdict);
        let merits = compared(verdict, (&file, &related));
        let words = [judgement(verdict), decision(action, verdict)].map(str::to_owned);
        let [judgement, decision] = words;
        [judgement, decision, merits, hashes(&file), hashes(&related)]
    }

    /// The files it was judged beside.
    fn related(&self, verdict: &'a Verdict) -> Vec<&'a Facts> {
        let (held, paths) = match verdict {
            Verdict::Covered { by } => (&self.library, std::slice::from_ref(by)),
            Verdict::Redundant { of } => (&self.takeout, std::slice::from_ref(of)),
            Verdict::Review { doubt: Doubt::Poorer, candidates } => (&self.takeout, &**candidates),
            Verdict::Review { candidates, .. } => (&self.library, &**candidates),
            Verdict::Import => return Vec::new(),
        };
        paths.iter().filter_map(|path| held.get(path.as_path()).copied()).collect()
    }
}

fn hashes(files: &[&Facts]) -> String {
    files.iter().map(|facts| facts.content.to_string()).collect::<Vec<_>>().join("; ")
}

/// What a file in doubt and the first it may be have over each other.
fn compared(verdict: &Verdict, sides: (&[&Facts], &[&Facts])) -> String {
    match (verdict, sides) {
        (Verdict::Review { .. }, ([file], [other, ..])) => quality(file, other),
        _ => String::new(),
    }
}

const fn judgement(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Covered { .. } => "in the library",
        Verdict::Redundant { .. } => "twice in the Takeout",
        Verdict::Import => "new",
        Verdict::Review { .. } => "in doubt",
    }
}

const fn decision(action: &Action, verdict: &Verdict) -> &'static str {
    match (action, verdict) {
        (Action::Decide { .. }, _) => "waits for the reviewer",
        (Action::Copy(_), Verdict::Review { .. }) => "reviewer chose the Takeout's",
        (Action::Skip { why: SkipReason::KeptOriginal, .. }, _) => "reviewer kept the original",
        (Action::Skip { why: SkipReason::LeftOut, .. }, _) => "reviewer left it out",
        _ => "automatic",
    }
}

/// What each of two versions has over the other.
fn quality(file: &Facts, other: &Facts) -> String {
    let words = |merits: Vec<Merit>| merits.into_iter().map(Merit::words).collect::<Vec<_>>();
    let sides = [("this", file.merits_over(other)), ("related", other.merits_over(file))];
    let told = sides.into_iter().filter(|(_, merits)| !merits.is_empty());
    let told = told.map(|(side, merits)| format!("{side}: {}", words(merits).join(", ")));
    told.collect::<Vec<_>>().join("; ")
}
