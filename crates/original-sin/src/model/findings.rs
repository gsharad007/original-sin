use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::{Action, Choice, Decisions, Gains, Plan};
use sin_engine::Scan;

use super::Screen;
use super::absolving::Absolving;
use super::brings::Brings;
use super::bucket::{Bucket, Filter};
use super::command::{Cmd, ScanRequest};
use super::message::Msg;
use super::preview::{Preview, is_previewable};
use super::setup::Setup;
use super::tally::Tally;

mod query;

/// Whether the user is being asked to confirm the copying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commit {
    /// Not asked.
    Idle,
    /// Asked, and not yet answered.
    Confirming,
}

/// What the scan found, and what the user has chosen.
#[derive(Debug)]
pub struct Findings {
    /// The scan.
    pub scan: Arc<Scan>,
    /// What was scanned, and how.
    pub request: ScanRequest,
    /// The user's choice for each file in doubt.
    pub decisions: Decisions,
    /// What to do with each Takeout file, in the scan's order.
    pub actions: Vec<Action>,
    /// The counts the screen shows.
    pub tally: Tally,
    /// The albums, people and favourites that would come with the photos,
    /// or go to those already in the library.
    pub gains: Gains,
    /// Which files the list shows.
    pub filter: Filter,
    /// The files the list shows, by their place in the scan's order.
    pub visible: Vec<usize>,
    /// The Takeout file picked.
    pub selected: Option<PathBuf>,
    /// Whether the user is being asked to confirm the copying.
    pub commit: Commit,
    /// The picked file's preview.
    pub preview: Preview,
    plan: Plan,
}

impl Findings {
    /// The findings of `scan`, every file listed and nothing chosen.
    #[must_use]
    pub fn new(scan: Scan, request: ScanRequest) -> Self {
        let plan = Plan::new(&scan.library, &scan.takeout, scan.judgements.clone(), request.layout);
        Self {
            scan: Arc::new(scan),
            request,
            decisions: Decisions::new(),
            actions: Vec::new(),
            tally: Tally::default(),
            gains: Gains::new(),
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
        let gains = self.scan.keepsakes.gains(&self.scan.judgements, &actions);
        Self { actions, tally: Tally { brings: Brings::of(&gains), ..tally }, gains, ..self }
    }

    fn filtered(self, filter: Filter) -> Self {
        let judgements = self.scan.judgements.iter().enumerate();
        let visible =
            judgements.filter(|(_, j)| filter.admits(j)).map(|(index, _)| index).collect();
        Self { filter, visible, ..self }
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
            Msg::Commit if self.commit == Commit::Confirming => self.absolve(),
            Msg::ExportReport => self.export(),
            Msg::Restart => (Screen::Setup(Setup::from_request(self.request, None)), vec![]),
            other => keep(self.review(other)),
        }
    }

    /// The findings after a choice, a selection, a preview or a step
    /// towards committing that stays on this screen.
    fn review(self, msg: Msg) -> Self {
        match msg {
            Msg::Show(filter) => self.show(filter),
            Msg::Select(path) => Self { selected: Some(path), ..self },
            Msg::Decide(choice) => self.decide_selected(choice),
            Msg::DecideAll(choice) => self.decide_all(choice),
            Msg::ImportAllRicher => self.import_all_richer(),
            Msg::PreviewReady(path, bytes) => self.preview_ready(&path, bytes),
            Msg::AskCommit if self.tally.anything() => Self { commit: Commit::Confirming, ..self },
            Msg::DropCommit => Self { commit: Commit::Idle, ..self },
            _ => self,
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

    /// How many files of the Takeout could not be read.
    fn unread(&self) -> usize {
        let takeout = &self.request.takeout;
        self.scan.unreadable.iter().filter(|file| file.path.starts_with(takeout)).count()
    }

    fn absolve(self) -> (Screen, Vec<Cmd>) {
        let jobs = self.jobs();
        let command = Cmd::Absolve { request: self.request.clone(), jobs };
        let unread = self.unread();
        let gains = self.gains;
        let absolving = Absolving { unread, gains, ..Absolving::new(self.request, self.actions) };
        (Screen::Absolving(absolving), vec![command])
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
