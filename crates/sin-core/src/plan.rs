use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::layout::Layout;
use crate::moment::UtcSecond;
use crate::place::Place;
use crate::verdict::{Doubt, Judgement, Tier, Verdict};

/// What the user chose for a file in doubt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Keep the library's photo and skip the Takeout file.
    KeepOriginal,
    /// Copy the Takeout file into the library.
    ImportTakeout,
}

/// The user's choice for each Takeout file in doubt, by its path.
pub type Decisions = BTreeMap<PathBuf, Choice>;

/// A file to copy from the Takeout into the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyJob {
    /// Where the file is, within the Takeout.
    pub from: PathBuf,
    /// Where the copy goes, within the library.
    pub to: PathBuf,
    /// The time to set as the copy's last change.
    pub stamp: Option<UtcSecond>,
    /// When the Takeout says it was taken, to keep beside the copy.
    pub taken: Option<UtcSecond>,
    /// The hash the file must have.
    pub content: ContentHash,
    /// How many bytes the file holds.
    pub bytes: u64,
    /// Where the Takeout says it was taken, to keep beside the copy.
    pub place: Option<Place>,
    /// The caption the Takeout gives it, to keep beside the copy.
    pub caption: Option<String>,
}

/// Why a Takeout file is not copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The library already holds it.
    Covered {
        /// The library photo that holds it.
        by: PathBuf,
        /// How surely.
        tier: Tier,
    },
    /// Another Takeout file has the same bytes and stands for it.
    Redundant {
        /// The Takeout file that stands for it.
        of: PathBuf,
    },
    /// The user chose the library's photo.
    KeptOriginal,
}

/// What to do with one Takeout file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Action {
    /// Copy it into the library.
    Copy(CopyJob),
    /// Leave it out.
    Skip {
        /// Where the file is, within the Takeout.
        path: PathBuf,
        /// Why it is left out.
        why: SkipReason,
    },
    /// Ask the user, who has not chosen yet.
    Decide {
        /// Where the file is, within the Takeout.
        path: PathBuf,
        /// Why it is in doubt.
        doubt: Doubt,
        /// The library photos it may be.
        candidates: Vec<PathBuf>,
    },
}

/// The copies, skips and questions that follow from a scan.
#[derive(Clone, Debug)]
pub struct Plan {
    items: Vec<(Facts, Verdict)>,
    layout: Layout,
    taken_names: BTreeSet<String>,
}

impl Plan {
    /// The plan for the judged Takeout files, filing copies in `layout` and
    /// naming none like a library file.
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

    /// What to do with each judged file, given the user's choices: a file in
    /// doubt is copied or skipped as chosen, or left to decide. Copies get
    /// names no other file in their folder has.
    #[must_use]
    pub fn actions(&self, decisions: &Decisions) -> Vec<Action> {
        let mut taken = BTreeSet::new();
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
        let to = unique_destination(wanted, |name| {
            self.taken_names.contains(name) || taken.contains(name)
        });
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

fn unique_destination(wanted: PathBuf, taken: impl Fn(&str) -> bool) -> PathBuf {
    let stem = wanted.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension =
        wanted.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let numbered = (1..).map(|n| wanted.with_file_name(format!("{stem}_{n}{extension}")));
    std::iter::once(wanted.clone())
        .chain(numbered)
        .find(|candidate| !taken(&name_key(candidate)))
        .unwrap_or(wanted)
}
