use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use eframe::egui;
use sin_core::Action;
use sin_engine::{Cancel, Cancelled, Outcome, Progress, ScanOptions, choose_roots};

use crate::model::{Cmd, Model, Msg, ScanEnd, ScanRequest, Screen, Side};
use crate::{settings, theme, view};

pub struct Shell {
    model: Model,
    inbox: Receiver<Msg>,
    outbox: Sender<Msg>,
    cancel: Cancel,
}

impl Shell {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let setup = settings::restore(|key| cc.storage.and_then(|storage| storage.get_string(key)));
        let (outbox, inbox) = channel();
        Self { model: Model::new(Screen::Setup(setup)), inbox, outbox, cancel: Cancel::default() }
    }

    fn apply(&mut self, msg: Msg, ctx: &egui::Context) {
        for command in self.model.step(msg) {
            self.run(command, ctx);
        }
    }

    fn run(&mut self, command: Cmd, ctx: &egui::Context) {
        let (outbox, ctx) = (self.outbox.clone(), ctx.clone());
        match command {
            Cmd::PickFolder(side) => detach(move || pick_folder(side, &outbox, &ctx)),
            Cmd::PickZip => detach(move || pick_zip(&outbox, &ctx)),
            Cmd::LoadPreview { request, path } => {
                detach(move || load_preview(&request, path, &outbox, &ctx));
            }
            Cmd::Cancel => self.cancel.request(),
            Cmd::SaveReport { actions, outcomes } => {
                detach(move || save_report(&actions, &outcomes));
            }
            Cmd::OpenFolder(path) => detach(move || open_folder(&path)),
            long @ (Cmd::Scan(_) | Cmd::Absolve { .. }) => self.run_long(long, outbox, ctx),
        }
    }

    fn run_long(&mut self, command: Cmd, outbox: Sender<Msg>, ctx: egui::Context) {
        let cancel = self.fresh_cancel();
        match command {
            Cmd::Scan(request) => {
                detach(move || scan_in_background(&request, &cancel, &outbox, &ctx));
            }
            Cmd::Absolve { request, jobs } => {
                detach(move || absolve_in_background(&request, &jobs, &cancel, &outbox, &ctx));
            }
            _ => {}
        }
    }

    fn fresh_cancel(&mut self) -> Cancel {
        self.cancel = Cancel::default();
        self.cancel.clone()
    }
}

fn detach(job: impl FnOnce() + Send + 'static) {
    drop(thread::spawn(job));
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(msg) = self.inbox.try_recv() {
            self.apply(msg, &ctx);
        }
        for msg in view::view(&self.model, ui) {
            self.apply(msg, &ctx);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let setup = self.model.setup_snapshot();
        for (key, value) in settings::pairs(&setup) {
            storage.set_string(key, value);
        }
    }
}

fn pick_folder(side: Side, outbox: &Sender<Msg>, ctx: &egui::Context) {
    if let Some(path) = rfd::FileDialog::new().pick_folder() {
        drop(outbox.send(Msg::Picked(side, path)));
        ctx.request_repaint();
    }
}

fn pick_zip(outbox: &Sender<Msg>, ctx: &egui::Context) {
    let chosen = rfd::FileDialog::new().add_filter("Takeout zip", &["zip"]).pick_file();
    if let Some(path) = chosen {
        drop(outbox.send(Msg::Picked(Side::Takeout, path)));
        ctx.request_repaint();
    }
}

fn load_preview(request: &ScanRequest, path: PathBuf, outbox: &Sender<Msg>, ctx: &egui::Context) {
    let bytes = choose_roots(&request.library, &request.takeout)
        .ok()
        .and_then(|roots| sin_engine::read_takeout_file(&roots, &path).ok())
        .map(Arc::<[u8]>::from);
    drop(outbox.send(Msg::PreviewReady(path, bytes)));
    ctx.request_repaint();
}

fn cache_folder() -> Option<PathBuf> {
    eframe::storage_dir(crate::text::TITLE).map(|folder| folder.join("scans"))
}

fn progress_to(outbox: &Sender<Msg>, ctx: &egui::Context) -> impl Fn(Progress) + Sync {
    let (outbox, ctx) = (outbox.clone(), ctx.clone());
    move |progress| {
        drop(outbox.send(Msg::Progress(progress)));
        ctx.request_repaint();
    }
}

fn scan_in_background(
    request: &ScanRequest,
    cancel: &Cancel,
    outbox: &Sender<Msg>,
    ctx: &egui::Context,
) {
    let end = match choose_roots(&request.library, &request.takeout) {
        Err(failure) => ScanEnd::Failed(failure.to_string()),
        Ok(roots) => {
            let options = ScanOptions { depth: request.depth, cache_folder: cache_folder() };
            match sin_engine::scan(&roots, &options, cancel, &progress_to(outbox, ctx)) {
                Ok(scan) => ScanEnd::Done(Box::new(scan)),
                Err(Cancelled) => ScanEnd::Cancelled,
            }
        }
    };
    drop(outbox.send(Msg::ScanEnded(end)));
    ctx.request_repaint();
}

fn absolve_in_background(
    request: &ScanRequest,
    jobs: &[sin_core::CopyJob],
    cancel: &Cancel,
    outbox: &Sender<Msg>,
    ctx: &egui::Context,
) {
    let outcomes = choose_roots(&request.library, &request.takeout)
        .map(|roots| sin_engine::absolve(&roots, jobs, cancel, &progress_to(outbox, ctx)))
        .unwrap_or_default();
    drop(outbox.send(Msg::Absolved(outcomes)));
    ctx.request_repaint();
}

fn save_report(actions: &[Action], outcomes: &Arc<Vec<Outcome>>) {
    let chosen = rfd::FileDialog::new().set_file_name("original-sin-report.csv").save_file();
    let Some(path) = chosen else { return };
    if let Err(error) = write_report_file(&path, actions, outcomes) {
        eprintln!("could not write {}: {error}", path.display());
    }
}

fn write_report_file(
    path: &Path,
    actions: &[Action],
    outcomes: &[Outcome],
) -> Result<(), csv::Error> {
    File::create(path)
        .map_err(csv::Error::from)
        .and_then(|file| sin_engine::write_report(file, actions, outcomes))
}

const fn opener() -> &'static str {
    if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

fn open_folder(path: &Path) {
    if let Err(error) = Command::new(opener()).arg(path).spawn() {
        eprintln!("could not open {}: {error}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use eframe::Storage as _;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use image::{ImageFormat, Rgb, RgbImage};
    use sin_core::{CopyJob, Layout, Plan};
    use sin_engine::{Phase, Scan, Thoroughness};
    use tempfile::TempDir;

    use super::*;
    use crate::model::Scanning;

    struct Memory(BTreeMap<String, String>);

    impl eframe::Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    struct Rig {
        shell: Shell,
        library: TempDir,
        takeout: TempDir,
    }

    fn rig() -> Rig {
        let (outbox, inbox) = channel();
        let shell = Shell { model: Model::default(), inbox, outbox, cancel: Cancel::default() };
        Rig {
            shell,
            library: TempDir::new().expect("temp"),
            takeout: TempDir::new().expect("temp"),
        }
    }

    impl Rig {
        fn request(&self) -> ScanRequest {
            ScanRequest {
                library: self.library.path().to_path_buf(),
                takeout: self.takeout.path().to_path_buf(),
                layout: Layout::YearDay,
                depth: Thoroughness::Quick,
            }
        }

        fn photo(&self, name: &str, shade: u8) {
            let image = RgbImage::from_pixel(8, 8, Rgb([shade, 1, 2]));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image.write_to(&mut bytes, ImageFormat::Png).expect("encode");
            std::fs::write(self.takeout.path().join(name), bytes.into_inner()).expect("write");
        }

        fn messages(&self) -> impl Iterator<Item = Msg> + '_ {
            std::iter::from_fn(|| self.shell.inbox.recv_timeout(Duration::from_secs(20)).ok())
        }

        fn next_end(&self) -> ScanEnd {
            self.messages()
                .find_map(|msg| if let Msg::ScanEnded(end) = msg { Some(end) } else { None })
                .expect("scan end")
        }

        fn next_absolved(&self) -> Vec<Outcome> {
            self.messages()
                .find_map(|msg| if let Msg::Absolved(done) = msg { Some(done) } else { None })
                .expect("absolved")
        }
    }

    fn jobs_of(scan: &Scan) -> Vec<CopyJob> {
        let plan =
            Plan::new(&scan.library, &scan.takeout, scan.judgements.clone(), Layout::YearDay);
        plan.actions(&sin_core::Decisions::new())
            .into_iter()
            .filter_map(|a| if let Action::Copy(job) = a { Some(job) } else { None })
            .collect()
    }

    #[test]
    fn a_scan_command_reports_the_scan_back() {
        let mut rig = rig();
        rig.photo("a.png", 10);
        let ctx = egui::Context::default();
        rig.shell.run(Cmd::Scan(rig.request()), &ctx);
        let ScanEnd::Done(scan) = rig.next_end() else { panic!("scan should finish") };
        assert_eq!(scan.takeout.len(), 1);
    }

    #[test]
    fn a_scan_of_a_missing_folder_fails_with_a_reason() {
        let rig = rig();
        let request = ScanRequest { library: "/definitely/not/here".into(), ..rig.request() };
        scan_in_background(
            &request,
            &Cancel::default(),
            &rig.shell.outbox,
            &egui::Context::default(),
        );
        let ScanEnd::Failed(reason) = rig.next_end() else { panic!("scan should fail") };
        assert!(reason.contains("/definitely/not/here"));
    }

    #[test]
    fn a_cancelled_scan_says_so() {
        let rig = rig();
        rig.photo("a.png", 10);
        let cancel = Cancel::default();
        cancel.request();
        scan_in_background(&rig.request(), &cancel, &rig.shell.outbox, &egui::Context::default());
        assert!(matches!(rig.next_end(), ScanEnd::Cancelled));
    }

    #[test]
    fn cancelling_does_not_poison_the_next_scan() {
        let mut rig = rig();
        rig.photo("a.png", 10);
        let ctx = egui::Context::default();
        rig.shell.run(Cmd::Cancel, &ctx);
        assert!(rig.shell.cancel.is_requested());
        rig.shell.run(Cmd::Scan(rig.request()), &ctx);
        assert!(matches!(rig.next_end(), ScanEnd::Done(_)));
    }

    #[test]
    fn a_cancel_request_in_the_model_reaches_the_engine() {
        let mut rig = rig();
        let request = rig.request();
        rig.shell.model = Model::new(Screen::Scanning(Scanning::new(request)));
        rig.shell.apply(Msg::CancelRequested, &egui::Context::default());
        assert!(rig.shell.cancel.is_requested());
    }

    #[test]
    fn an_absolve_command_copies_and_reports_the_outcomes() {
        let mut rig = rig();
        rig.photo("a.png", 10);
        let ctx = egui::Context::default();
        rig.shell.run(Cmd::Scan(rig.request()), &ctx);
        let ScanEnd::Done(scan) = rig.next_end() else { panic!("scan should finish") };
        let jobs = jobs_of(&scan);
        rig.shell.run(Cmd::Absolve { request: rig.request(), jobs: jobs.clone() }, &ctx);
        let outcomes = rig.next_absolved();
        assert!(outcomes.iter().all(|o| o.result.is_ok()) && outcomes.len() == jobs.len());
        assert!(rig.library.path().join(&jobs[0].to).exists());
    }

    #[test]
    fn absolving_without_reachable_folders_reports_nothing_copied() {
        let rig = rig();
        let request = ScanRequest { takeout: "/definitely/not/here".into(), ..rig.request() };
        let ctx = egui::Context::default();
        absolve_in_background(&request, &[], &Cancel::default(), &rig.shell.outbox, &ctx);
        assert!(rig.next_absolved().is_empty());
    }

    #[test]
    fn a_preview_command_returns_the_takeout_bytes() {
        let mut rig = rig();
        rig.photo("a.png", 10);
        rig.shell.run(
            Cmd::LoadPreview { request: rig.request(), path: "a.png".into() },
            &egui::Context::default(),
        );
        let Msg::PreviewReady(path, bytes) =
            rig.shell.inbox.recv_timeout(Duration::from_secs(10)).expect("message")
        else {
            panic!("preview expected")
        };
        assert_eq!(path, PathBuf::from("a.png"));
        assert!(bytes.is_some_and(|b| !b.is_empty()));
    }

    #[test]
    fn a_preview_of_a_missing_file_returns_nothing() {
        let rig = rig();
        load_preview(
            &rig.request(),
            "gone.png".into(),
            &rig.shell.outbox,
            &egui::Context::default(),
        );
        let Msg::PreviewReady(_, bytes) = rig.shell.inbox.try_recv().expect("message") else {
            panic!("preview expected")
        };
        assert!(bytes.is_none());
    }

    #[test]
    fn progress_is_forwarded_to_the_model() {
        let rig = rig();
        let ctx = egui::Context::default();
        let report = progress_to(&rig.shell.outbox, &ctx);
        report(Progress { phase: Phase::Copying, done: 3, total: 9 });
        let Msg::Progress(progress) = rig.shell.inbox.try_recv().expect("message") else {
            panic!("progress expected")
        };
        assert_eq!((progress.done, progress.total), (3, 9));
    }

    #[test]
    fn the_setup_is_saved_for_the_next_launch() {
        let mut rig = rig();
        drop(rig.shell.model.step(Msg::Picked(Side::Library, "/photos".into())));
        let mut storage = Memory(BTreeMap::new());
        eframe::App::save(&mut rig.shell, &mut storage);
        assert_eq!(storage.get_string("library").as_deref(), Some("/photos"));
        assert_eq!(storage.get_string("depth").as_deref(), Some("quick"));
    }

    #[test]
    fn the_cache_lives_in_a_scans_folder() {
        assert!(cache_folder().is_none_or(|folder| folder.ends_with("scans")));
    }

    #[test]
    fn a_report_is_written_where_asked_and_a_bad_path_is_an_error() {
        let folder = TempDir::new().expect("temp");
        let file = folder.path().join("report.csv");
        write_report_file(&file, &[], &[]).expect("written");
        assert!(std::fs::read_to_string(&file).expect("read").starts_with("takeout,action"));
        assert!(write_report_file(&folder.path().join("no/such/dir.csv"), &[], &[]).is_err());
    }

    #[test]
    fn the_folder_opener_matches_the_platform() {
        let expected = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        assert_eq!(opener(), expected);
    }

    #[test]
    fn the_app_draws_setup_and_applies_messages_from_background_work() {
        let mut harness = Harness::builder().build_eframe(|cc| Shell::new(cc));
        harness.get_by_label("Your library");
        let outbox = harness.state().outbox.clone();
        outbox.send(Msg::Picked(Side::Library, "/photos".into())).expect("sent");
        harness.run();
        assert_eq!(harness.state().model.setup_snapshot().library, Some(PathBuf::from("/photos")));
    }
}
