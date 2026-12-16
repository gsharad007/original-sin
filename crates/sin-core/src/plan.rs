use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::layout::Layout;
use crate::moment::UtcSecond;
use crate::place::Place;
use crate::verdict::{Doubt, Judgement, Tier, Verdict};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    KeepOriginal,
    ImportTakeout,
}

pub type Decisions = BTreeMap<PathBuf, Choice>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyJob {
    pub from: PathBuf,
    pub to: PathBuf,
    pub stamp: Option<UtcSecond>,
    pub taken: Option<UtcSecond>,
    pub content: ContentHash,
    pub bytes: u64,
    pub place: Option<Place>,
    pub caption: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    Covered { by: PathBuf, tier: Tier },
    Redundant { of: PathBuf },
    KeptOriginal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Action {
    Copy(CopyJob),
    Skip { path: PathBuf, why: SkipReason },
    Decide { path: PathBuf, doubt: Doubt, candidates: Vec<PathBuf> },
}

#[derive(Clone, Debug)]
pub struct Plan {
    items: Vec<(Facts, Verdict)>,
    layout: Layout,
    taken_names: BTreeSet<String>,
}

impl Plan {
    #[must_use]
    pub fn new(
        library: &[Facts],
        takeout: &[Facts],
        judgements: Vec<Judgement>,
        layout: Layout,
    ) -> Self {
        let by_path: BTreeMap<&Path, &Facts> = takeout.iter().map(|f| (f.path(), f)).collect();
        let items = judgements
            .into_iter()
            .filter_map(|j| Some((by_path.get(j.takeout.as_path())?.to_owned().clone(), j.verdict)))
            .collect();
        let taken_names = library.iter().map(|f| name_key(f.path())).collect();
        Self { items, layout, taken_names }
    }

    #[must_use]
    pub fn actions(&self, decisions: &Decisions) -> Vec<Action> {
        let mut taken = self.taken_names.clone();
        self.items
            .iter()
            .map(|(facts, verdict)| self.action_for(facts, verdict, decisions, &mut taken))
            .collect()
    }

    fn action_for(
        &self,
        facts: &Facts,
        verdict: &Verdict,
        decisions: &Decisions,
        taken: &mut BTreeSet<String>,
    ) -> Action {
        let path = facts.path.clone();
        match verdict {
            Verdict::Import => self.copy(facts, taken),
            Verdict::Covered { by, tier } => {
                skip(path, SkipReason::Covered { by: by.clone(), tier: *tier })
            }
            Verdict::Redundant { of } => skip(path, SkipReason::Redundant { of: of.clone() }),
            Verdict::Review { doubt, candidates } => match decisions.get(&path) {
                Some(Choice::ImportTakeout) => self.copy(facts, taken),
                Some(Choice::KeepOriginal) => skip(path, SkipReason::KeptOriginal),
                None => Action::Decide { path, doubt: *doubt, candidates: candidates.clone() },
            },
        }
    }

    fn copy(&self, facts: &Facts, taken: &mut BTreeSet<String>) -> Action {
        let wanted = self.layout.folder(facts.calendar_date()).join(file_name(facts.path()));
        let to = unique_destination(taken, wanted);
        taken.insert(name_key(&to));
        Action::Copy(CopyJob {
            from: facts.path.clone(),
            to,
            stamp: facts.stamp(),
            taken: facts.utc,
            content: facts.content,
            bytes: facts.bytes,
            place: facts.place,
            caption: facts.caption.clone(),
        })
    }
}

const fn skip(path: PathBuf, why: SkipReason) -> Action {
    Action::Skip { path, why }
}

fn file_name(path: &Path) -> PathBuf {
    path.file_name().map(PathBuf::from).unwrap_or_default()
}

fn name_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn unique_destination(taken: &BTreeSet<String>, wanted: PathBuf) -> PathBuf {
    let stem = wanted.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension =
        wanted.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let numbered = (1..).map(|n| wanted.with_file_name(format!("{stem}_{n}{extension}")));
    std::iter::once(wanted.clone())
        .chain(numbered)
        .find(|candidate| !taken.contains(&name_key(candidate)))
        .unwrap_or(wanted)
}
