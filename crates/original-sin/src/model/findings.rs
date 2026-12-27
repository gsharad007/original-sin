use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::{Action, Decisions, Gains, Plan};
use sin_engine::Scan;

use super::Screen;
use super::absolving::Absolving;
use super::bucket::{Bucket, Filter};
use super::command::{Beside, Cmd, ScanRequest};
use super::message::Msg;
use super::preview::{Looks, Preview, is_previewable};
use super::setup::Setup;
use super::tally::Tally;
pub use query::Told;
use shelf::Shelves;
use weighing::Weighing;
pub use weighing::gains_of;

mod again;
mod choosing;
mod leaving;
mod listed;
mod query;
mod shelf;
mod weighing;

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
    pub actions: Arc<Vec<Action>>,
    /// The counts the screen shows.
    pub tally: Tally,
    /// The albums, people and favourites that would come with the photos,
    /// or go to those already in the library.
    pub gains: Gains,
    weighing: Weighing,
    /// Whether the library's photos that are in Google's bin are to be
    /// rejected.
    pub rejects_binned: bool,
    /// Which files the list shows.
    pub filter: Filter,
    /// The words the files listed must all be of.
    pub narrow: String,
    /// How many bytes the library's disk has free, if known.
    pub free: Option<u64>,
    /// The files the list shows, by their place in the scan's order.
    pub visible: Vec<usize>,
    /// The Takeout file picked.
    pub selected: Option<PathBuf>,
    /// Whether the user is being asked to confirm the copying.
    pub commit: Commit,
    /// What is shown of the picked file.
    pub looks: Looks,
    plan: Plan,
    shelves: Shelves,
}

impl Findings {
    /// The findings of `scan`, every file listed and nothing chosen.
    #[must_use]
    pub fn new(scan: Scan, request: ScanRequest) -> Self {
        Self::unlisted(scan, request).refreshed().filtered(Filter::Everything)
    }

    fn unlisted(scan: Scan, request: ScanRequest) -> Self {
        let plan = Plan::new(&scan.library, &scan.takeout, scan.judgements.clone(), request.layout);
        Self {
            shelves: Shelves::of(&scan),
            scan: Arc::new(scan),
            request,
            decisions: Decisions::new(),
            actions: Arc::default(),
            tally: Tally::default(),
            gains: Gains::new(),
            weighing: Weighing::Done,
            rejects_binned: false,
            filter: Filter::Everything,
            narrow: String::new(),
            free: None,
            visible: Vec::new(),
            selected: None,
            commit: Commit::Idle,
            looks: Looks::default(),
            plan,
        }
    }

    fn refreshed(self) -> Self {
        let actions = Arc::new(self.plan.actions(&self.decisions));
        Self { actions, ..self }.weighed()
    }

    fn filtered(self, filter: Filter) -> Self {
        let visible = self.listed(filter);
        Self { filter, visible, ..self }.picking_listed()
    }

    /// Picks no file that the list does not show, as keys choose for the
    /// one picked; when reviewing, the first in doubt in its place.
    fn picking_listed(self) -> Self {
        let listed = self.selected.clone().filter(|path| self.row_of(path).is_some());
        let is_reviewing = self.filter == Filter::Only(Bucket::NeedsReview);
        let first = || self.next_pending(None).filter(|_| is_reviewing);
        let selected = listed.or_else(first);
        Self { selected, ..self }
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
        let another = self.selected.clone().filter(|path| Some(path.as_path()) != before);
        let Some(path) = another else { return (self, vec![]) };
        let (beside, better) = self.asked_for(self.better_than(&path));
        let measured = self.compared_pictures(&path);
        let (preview, mut wanted) = self.asked_for(Some(path));
        wanted.extend(better);
        wanted.extend(measured);
        (Self { looks: Looks { preview, beside, sharpness: None }, ..self }, wanted)
    }

    /// The preview of a Takeout file still to be read, and what reads it.
    fn asked_for(&self, path: Option<PathBuf>) -> (Preview, Vec<Cmd>) {
        let Some(path) = path.filter(|path| is_previewable(path)) else {
            return (Preview::Nothing, vec![]);
        };
        let wanted = Cmd::LoadPreview { request: self.request.clone(), path: path.clone() };
        (Preview::Loading(path), vec![wanted])
    }

    /// What measures how sharp a file in doubt is and the first photo it may
    /// be; nothing for one compared with none.
    fn compared_pictures(&self, path: &Path) -> Option<Cmd> {
        let other = self.compared_with(path)?;
        let is_taken = self.better_than(path).is_some();
        let other = if is_taken { Beside::Takeout(other) } else { Beside::Library(other) };
        Some(Cmd::Measure { request: self.request.clone(), path: path.to_path_buf(), other })
    }

    fn step(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::Commit if self.commit == Commit::Confirming && self.lacking().is_none() => {
                self.absolve()
            }
            Msg::ExportReport => self.export(),
            Msg::Restart => (Screen::Setup(Setup::from_request(self.request, None)), vec![]),
            Msg::AskCommit if self.tally.anything() => self.ask(),
            Msg::Decide(_)
            | Msg::DecideAll(_)
            | Msg::DecideListed(_)
            | Msg::ImportAllRicher
            | Msg::KeepAllSame
            | Msg::LeaveOutEdited => self.chosen(&msg).kept(),
            Msg::Weighed(gains) => self.gained(gains),
            other => keep(self.review(other)),
        }
    }

    /// The findings after a choice, a selection, a preview or a step
    /// towards committing that stays on this screen.
    fn review(self, msg: Msg) -> Self {
        match msg {
            Msg::Show(filter) => self.show(filter),
            Msg::Select(path) => Self { selected: Some(path), ..self },
            Msg::Narrow(narrow) => self.narrowed(narrow),
            Msg::ChoicesFound(kept) => self.taking_up(kept),
            Msg::LibrarySeen(seen) if seen.library == self.request.library => {
                Self { free: seen.free, ..self }
            }
            Msg::RejectBinned(rejects) => self.rejecting_binned(rejects),
            Msg::DropCommit => Self { commit: Commit::Idle, ..self },
            other => self.looked(other),
        }
    }

    /// The findings with more to show of the file picked.
    fn looked(self, msg: Msg) -> Self {
        match msg {
            Msg::PreviewReady(path, bytes) => self.preview_ready(&path, bytes),
            Msg::Measured(path, sharpness) if self.is_picked(&path) => {
                Self { looks: Looks { sharpness: Some(sharpness), ..self.looks }, ..self }
            }
            _ => self,
        }
    }

    /// Lists files of one kind; those in doubt from the first to decide.
    fn show(self, filter: Filter) -> Self {
        let is_review = filter == Filter::Only(Bucket::NeedsReview);
        let selected = self.selected.clone().filter(|_| !is_review);
        Self { selected, ..self }.filtered(filter)
    }

    fn preview_ready(self, path: &Path, bytes: Option<Arc<[u8]>>) -> Self {
        let ready = bytes.map_or_else(
            || Preview::Failed(path.to_path_buf()),
            |bytes| Preview::Ready(path.to_path_buf(), bytes),
        );
        if self.is_picked(path) {
            Self { looks: Looks { preview: ready, ..self.looks }, ..self }
        } else if self.looks.beside.is_for(path) {
            Self { looks: Looks { beside: ready, ..self.looks }, ..self }
        } else {
            self
        }
    }

    /// Asks before copying, having looked again at what the disk has free.
    fn ask(self) -> (Screen, Vec<Cmd>) {
        let look = Cmd::LookAt(self.request.library.clone());
        let asked = Self { commit: Commit::Confirming, ..self.settled() };
        (Screen::Findings(Box::new(asked)), vec![look])
    }

    /// How many bytes the library's disk is short of for all of the copies.
    #[must_use]
    pub fn lacking(&self) -> Option<u64> {
        self.tally.copy_bytes.checked_sub(self.free?).filter(|lacking| *lacking > 0)
    }

    /// How many files of the Takeout could not be read.
    fn unread(&self) -> usize {
        let takeout = self.request.source();
        self.scan.unreadable.iter().filter(|file| file.path.starts_with(takeout)).count()
    }

    fn absolve(self) -> (Screen, Vec<Cmd>) {
        let this = self.settled();
        let jobs = this.jobs();
        let command = Cmd::Absolve { request: this.request.clone(), jobs };
        let unread = this.unread();
        let (gains, unreadable) = (this.gains_wanted(), this.scan.unreadable.clone());
        let absolving = Absolving::new(this.request, Arc::unwrap_or_clone(this.actions));
        let absolving = Absolving { unread, unreadable, gains, ..absolving };
        (Screen::Absolving(absolving), vec![command])
    }

    fn export(self) -> (Screen, Vec<Cmd>) {
        let (actions, unreadable) = (self.actions.to_vec(), self.scan.unreadable.clone());
        let command = Cmd::SaveReport { actions, outcomes: Arc::new(vec![]), unreadable };
        (Screen::Findings(Box::new(self)), vec![command])
    }
}

fn keep(findings: Findings) -> (Screen, Vec<Cmd>) {
    (Screen::Findings(Box::new(findings)), vec![])
}
