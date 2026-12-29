use sin_catalog::Collection;

use super::{App, Cmd, Msg, Tab, drive, library, phone, tasks, unless_none};
use crate::model::{self as merge, Screen, Side};
use crate::text;

impl App {
    /// Bringing photos from Google Drive, a phone or a backup.
    pub(super) fn bringing(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Drive(msg) => self.drive_step(msg),
            Msg::Phone(msg) => self.phone_step(msg),
            Msg::Home(msg) => self.home_step(msg),
            Msg::Restore(msg) => self.restore_step(msg),
            _ => Vec::new(),
        }
    }

    /// Keeps the import and Drive downloads in the task list, and says how
    /// they went when they end.
    pub(super) fn track_imports(&mut self) {
        for (kind, done, total) in self.import_counts() {
            let tasks = &mut self.library.tasks;
            match (tasks.is_running(kind), total) {
                (true, None) => {
                    tasks.finish(kind);
                    self.library.notice = self.told(kind).or_else(|| self.library.notice.take());
                }
                (false, None) => {}
                (false, Some(total)) => {
                    tasks.start(kind, total);
                    tasks.progress(kind, done, total);
                }
                (true, Some(total)) => tasks.progress(kind, done, total),
            }
        }
    }

    /// How far comparing, importing and downloading have got; no total when
    /// one is not under way.
    fn import_counts(&self) -> [(tasks::Kind, usize, Option<usize>); 4] {
        let counted = |progress: Option<&sin_engine::Progress>| {
            progress.map_or((0, Some(0)), |p| (p.done, Some(p.total)))
        };
        let (compare, import) = match &self.merge.screen {
            Screen::Scanning(s) => (counted(s.under_way.progress.as_ref()), (0, None)),
            Screen::Absolving(a) => ((0, None), counted(a.under_way.progress.as_ref())),
            _ => ((0, None), (0, None)),
        };
        let drive = match self.drive.stage {
            drive::Stage::Downloading { done, total, .. } => (done, Some(total)),
            _ => (0, None),
        };
        let phone = self.phone.progress().map_or((0, None), |(done, total)| (done, Some(total)));
        [
            (tasks::Kind::Compare, compare.0, compare.1),
            (tasks::Kind::Import, import.0, import.1),
            (tasks::Kind::Drive, drive.0, drive.1),
            (tasks::Kind::Phone, phone.0, phone.1),
        ]
    }

    /// What to tell the user when an import or a download ends.
    pub(super) fn told(&self, kind: tasks::Kind) -> Option<String> {
        match (kind, &self.merge.screen, &self.drive.stage) {
            (tasks::Kind::Import, Screen::Finished(finished), _) => {
                let summary = finished.summary();
                let failed = unless_none(summary.failed, "could not be copied; see Import.");
                let brings = text::brings(summary.brings);
                let brings = brings.map(|brings| format!(" Added {brings}.")).unwrap_or_default();
                Some(format!("Imported {} files.{brings}{failed}", text::count(summary.copied)))
            }
            (tasks::Kind::Drive, _, drive::Stage::Done { saved, failed, .. }) => {
                let failed = unless_none(failed.len(), "failed.");
                Some(format!("Downloaded {} files from Google Drive.{failed}", text::count(*saved)))
            }
            (tasks::Kind::Drive, _, drive::Stage::Failed(why)) => {
                Some(format!("Could not download from Google Drive: {why}"))
            }
            (tasks::Kind::Phone, ..) => phone::told(&self.phone.stage),
            _ => None,
        }
    }

    /// Shows the photos the import brought in, and nothing else.
    fn show_new(&mut self) -> Vec<Cmd> {
        let Screen::Finished(done) = &self.merge.screen else { return Vec::new() };
        let copied = done.outcomes.iter().filter(|outcome| outcome.result.is_ok());
        let paths = copied.map(|outcome| outcome.job.to.clone()).collect();
        self.visiting = None;
        let commands = self.switch(Tab::Library);
        drop(self.library.on(library::browse::Msg::Show(Collection::Paths(paths)).into()));
        commands
    }

    /// Steps the import; choosing where photos come from starts comparing
    /// them with the library at once, when there is one.
    pub(super) fn merge_step(&mut self, msg: merge::Msg) -> Vec<Cmd> {
        if matches!(msg, merge::Msg::ShowNew) {
            return self.show_new();
        }
        let finished = matches!(msg, merge::Msg::Absolved(_));
        let chose_library = matches!(msg, merge::Msg::Picked(Side::Library, _));
        if chose_library {
            self.visiting = None;
        }
        let mut commands = self.wizard(msg);
        if chose_library && self.tab != Tab::Import {
            commands.extend(self.open_library());
        }
        self.track_imports();
        if finished {
            commands.extend(self.after_import());
        }
        commands
    }

    fn wizard(&mut self, msg: merge::Msg) -> Vec<Cmd> {
        let chose_source = matches!(msg, merge::Msg::Picked(Side::Takeout, _));
        let mut steps = self.merge.step(msg);
        if chose_source {
            steps.extend(self.merge.step(merge::Msg::StartScan));
        }
        steps.into_iter().map(Cmd::Merge).collect()
    }

    /// Once an import ends: drops a phone's copies if they all went in, and
    /// reads the library again if it is the one open.
    fn after_import(&mut self) -> Vec<Cmd> {
        let Screen::Finished(done) = &self.merge.screen else { return Vec::new() };
        let mut commands: Vec<Cmd> = self
            .phone
            .imported(&done.request.takeout, done.all_in())
            .map(Cmd::Phone)
            .into_iter()
            .collect();
        let (root, gains) = (done.request.library.clone(), done.gains.clone());
        let keep = (!gains.is_empty()).then(|| self.library.gained(root, gains));
        commands.extend(keep.map(Cmd::Library));
        if self.library.root.is_some() && self.library.root == self.library_root() {
            let reload = self.library.on(library::load::Msg::Reload.into());
            commands.extend(reload.into_iter().map(Cmd::Library));
        }
        commands.extend(self.back_up_new());
        commands
    }

    /// Backs up at once what the import brought, if the user wants that.
    fn back_up_new(&mut self) -> Vec<Cmd> {
        let Screen::Finished(done) = &self.merge.screen else { return Vec::new() };
        let library = done.request.library.clone();
        let copied = done.outcomes.iter().any(|outcome| outcome.result.is_ok());
        let brought = copied || !done.gains.is_empty();
        let backups = brought.then(|| self.library.back_up_after_import(&library));
        backups.unwrap_or_default().into_iter().map(Cmd::Library).collect()
    }

    pub(super) fn drive_step(&mut self, msg: drive::Msg) -> Vec<Cmd> {
        let (commands, effect) = self.drive.on(msg);
        self.track_imports();
        let mut commands: Vec<Cmd> = commands.into_iter().map(Cmd::Drive).collect();
        if let drive::Effect::UseSource(folder) = effect {
            commands.extend(self.step(Msg::UseSource(folder)));
        }
        commands
    }

    pub(super) fn phone_step(&mut self, msg: phone::Msg) -> Vec<Cmd> {
        let (commands, effect) = self.phone.on(msg);
        self.track_imports();
        let mut commands: Vec<Cmd> = commands.into_iter().map(Cmd::Phone).collect();
        if let phone::Effect::UseSource(folder) = effect {
            commands.extend(self.step(Msg::UseSource(folder)));
        }
        commands
    }
}
