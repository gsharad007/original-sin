use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::{Action, Choice, CopyJob, Decisions, Doubt, Facts, Judgement, Plan, Verdict};
use sin_engine::Scan;

use super::Screen;
use super::absolving::Absolving;
use super::bucket::{Bucket, Filter};
use super::command::{Cmd, ScanRequest};
use super::message::Msg;
use super::preview::{Preview, is_previewable};
use super::setup::Setup;
use super::tally::Tally;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commit {
    Idle,
    Confirming,
}

#[derive(Debug)]
pub struct Findings {
    pub scan: Arc<Scan>,
    pub request: ScanRequest,
    pub decisions: Decisions,
    pub actions: Vec<Action>,
    pub tally: Tally,
    pub filter: Filter,
    pub visible: Vec<usize>,
    pub selected: Option<PathBuf>,
    pub commit: Commit,
    pub preview: Preview,
    plan: Plan,
}

impl Findings {
    #[must_use]
    pub fn new(scan: Scan, request: ScanRequest) -> Self {
        let plan = Plan::new(&scan.library, &scan.takeout, scan.judgements.clone(), request.layout);
        Self {
            scan: Arc::new(scan),
            request,
            decisions: Decisions::new(),
            actions: Vec::new(),
            tally: Tally::default(),
            filter: Filter::Everything,
            visible: Vec::new(),
            selected: None,
            commit: Commit::Idle,
            preview: Preview::Nothing,
            plan,
        }
        .refreshed()
        .filtered(Filter::Everything)
    }

    fn refreshed(self) -> Self {
        let actions = self.plan.actions(&self.decisions);
        let tally = Tally::of(&self.scan.judgements, &actions);
        Self { actions, tally, ..self }
    }

    fn filtered(self, filter: Filter) -> Self {
        let judgements = self.scan.judgements.iter().enumerate();
        let visible =
            judgements.filter(|(_, j)| filter.admits(j)).map(|(index, _)| index).collect();
        Self { filter, visible, ..self }
    }

    /// The judgement of the finding at `index` and what is to be done with it.
    #[must_use]
    pub fn row(&self, index: usize) -> Option<(&Judgement, &Action)> {
        Some((self.scan.judgements.get(index)?, self.actions.get(index)?))
    }

    #[must_use]
    pub fn takeout_facts(&self, path: &Path) -> Option<&Facts> {
        self.scan.takeout.iter().find(|facts| facts.path() == path)
    }

    #[must_use]
    pub fn library_facts(&self, path: &Path) -> Option<&Facts> {
        self.scan.library.iter().find(|facts| facts.path() == path)
    }

    #[must_use]
    pub fn jobs(&self) -> Vec<CopyJob> {
        self.actions
            .iter()
            .filter_map(
                |action| if let Action::Copy(job) = action { Some(job.clone()) } else { None },
            )
            .collect()
    }

    #[must_use]
    pub fn next_pending(&self, after: Option<&Path>) -> Option<PathBuf> {
        let count = self.actions.len();
        let start = after.and_then(|path| self.position(path)).map_or(0, |index| index + 1);
        (0..count)
            .map(|offset| (start + offset) % count)
            .find(|&index| matches!(self.actions.get(index), Some(Action::Decide { .. })))
            .and_then(|index| self.scan.judgements.get(index))
            .map(|judgement| judgement.takeout.clone())
    }

    fn position(&self, path: &Path) -> Option<usize> {
        self.scan.judgements.iter().position(|judgement| judgement.takeout == path)
    }

    #[must_use]
    pub fn richer_pending(&self) -> usize {
        self.pending_paths().filter(|path| self.is_richer(path)).count()
    }

    fn is_richer(&self, path: &Path) -> bool {
        self.scan.judgements.iter().any(|j| {
            j.takeout == path && matches!(j.verdict, Verdict::Review { doubt: Doubt::Richer, .. })
        })
    }

    fn pending_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.actions.iter().filter_map(|action| match action {
            Action::Decide { path, .. } => Some(path.clone()),
            _ => None,
        })
    }

    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        let before = self.selected.clone();
        match self.step(msg) {
            (Screen::Findings(findings), mut commands) => {
                let (findings, wanted) = findings.previewing(before.as_deref());
                commands.extend(wanted);
                (Screen::Findings(Box::new(findings)), commands)
            }
            other => other,
        }
    }

    fn previewing(self, before: Option<&Path>) -> (Self, Vec<Cmd>) {
        match self.selected.clone() {
            Some(path) if Some(path.as_path()) != before && is_previewable(&path) => {
                let request = self.request.clone();
                let wanted = Cmd::LoadPreview { request, path: path.clone() };
                (Self { preview: Preview::Loading(path), ..self }, vec![wanted])
            }
            _ => (self, vec![]),
        }
    }

    fn step(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::Show(filter) => keep(self.show(filter)),
            Msg::Select(path) => keep(Self { selected: Some(path), ..self }),
            Msg::Decide(choice) => keep(self.decide_selected(choice)),
            Msg::DecideAll(choice) => keep(self.decide_all(choice)),
            Msg::ImportAllRicher => keep(self.import_all_richer()),
            Msg::PreviewReady(path, bytes) => keep(self.preview_ready(&path, bytes)),
            Msg::AskCommit if self.tally.copies > 0 => {
                keep(Self { commit: Commit::Confirming, ..self })
            }
            Msg::DropCommit => keep(Self { commit: Commit::Idle, ..self }),
            Msg::Commit if self.commit == Commit::Confirming => self.absolve(),
            Msg::ExportReport => self.export(),
            Msg::Restart => (Screen::Setup(Setup::from_request(self.request, None)), vec![]),
            _ => keep(self),
        }
    }

    fn show(self, filter: Filter) -> Self {
        let selected = if filter == Filter::Only(Bucket::NeedsReview) {
            self.next_pending(None)
        } else {
            self.selected.clone()
        };
        Self { selected, ..self.filtered(filter) }
    }

    fn decide_selected(self, choice: Choice) -> Self {
        let Some(path) = self.selected.clone() else { return self };
        let decisions = with_choice(&self.decisions, &path, choice);
        let next = Self { decisions, ..self }.refreshed();
        let selected = next.next_pending(Some(&path));
        Self { selected, ..next }
    }

    fn decide_all(self, choice: Choice) -> Self {
        let decisions = self
            .pending_paths()
            .fold(self.decisions.clone(), |all, path| with_choice(&all, &path, choice));
        Self { decisions, selected: None, ..self }.refreshed()
    }

    fn import_all_richer(self) -> Self {
        let decisions = self
            .pending_paths()
            .filter(|path| self.is_richer(path))
            .fold(self.decisions.clone(), |all, path| {
                with_choice(&all, &path, Choice::ImportTakeout)
            });
        let next = Self { decisions, ..self }.refreshed();
        let selected = next.next_pending(None);
        Self { selected, ..next }
    }

    fn preview_ready(self, path: &Path, bytes: Option<std::sync::Arc<[u8]>>) -> Self {
        if self.selected.as_deref() != Some(path) {
            return self;
        }
        let preview = bytes.map_or_else(
            || Preview::Failed(path.to_path_buf()),
            |bytes| Preview::Ready(path.to_path_buf(), bytes),
        );
        Self { preview, ..self }
    }

    fn absolve(self) -> (Screen, Vec<Cmd>) {
        let jobs = self.jobs();
        let command = Cmd::Absolve { request: self.request.clone(), jobs };
        (Screen::Absolving(Absolving::new(self.request, self.actions)), vec![command])
    }

    fn export(self) -> (Screen, Vec<Cmd>) {
        let command = Cmd::SaveReport { actions: self.actions.clone(), outcomes: Arc::new(vec![]) };
        (Screen::Findings(Box::new(self)), vec![command])
    }
}

fn with_choice(decisions: &Decisions, path: &Path, choice: Choice) -> Decisions {
    let mut next = decisions.clone();
    next.insert(path.to_path_buf(), choice);
    next
}

fn keep(findings: Findings) -> (Screen, Vec<Cmd>) {
    (Screen::Findings(Box::new(findings)), vec![])
}
