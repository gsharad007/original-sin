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
    let written = File::create(&path)
        .map_err(csv::Error::from)
        .and_then(|file| sin_engine::write_report(file, actions, outcomes));
    if let Err(error) = written {
        eprintln!("could not write {}: {error}", path.display());
    }
}

fn open_folder(path: &Path) {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(error) = Command::new(opener).arg(path).spawn() {
        eprintln!("could not open {}: {error}", path.display());
    }
}
