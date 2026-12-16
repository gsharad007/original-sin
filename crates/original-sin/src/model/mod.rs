mod absolving;
mod bucket;
mod command;
mod findings;
mod finished;
mod message;
mod preview;
mod scanning;
mod setup;
mod tally;

pub use absolving::Absolving;
pub use bucket::{Bucket, Filter, Stance};
pub use command::{Cmd, ScanRequest, Side};
pub use findings::{Commit, Findings};
pub use finished::{Finished, Summary};
pub use message::{Msg, ScanEnd};
pub use preview::{Preview, is_previewable};
pub use scanning::Scanning;
pub use setup::Setup;
pub use tally::Tally;

#[derive(Debug)]
pub enum Screen {
    Setup(Setup),
    Scanning(Scanning),
    Findings(Box<Findings>),
    Absolving(Absolving),
    Finished(Finished),
}

#[derive(Debug)]
pub struct Model {
    pub screen: Screen,
}

impl Default for Model {
    fn default() -> Self {
        Self { screen: Screen::Setup(Setup::new()) }
    }
}

impl Model {
    #[must_use]
    pub const fn new(screen: Screen) -> Self {
        Self { screen }
    }

    #[must_use]
    pub fn setup_snapshot(&self) -> Setup {
        match &self.screen {
            Screen::Setup(setup) => setup.clone(),
            Screen::Scanning(scanning) => Setup::from_request(scanning.request.clone(), None),
            Screen::Findings(findings) => Setup::from_request(findings.request.clone(), None),
            Screen::Absolving(absolving) => Setup::from_request(absolving.request.clone(), None),
            Screen::Finished(finished) => Setup::from_request(finished.request.clone(), None),
        }
    }

    pub fn step(&mut self, msg: Msg) -> Vec<Cmd> {
        let (next, commands) = update(std::mem::take(self), msg);
        *self = next;
        commands
    }
}

#[must_use]
pub fn update(model: Model, msg: Msg) -> (Model, Vec<Cmd>) {
    let (screen, commands) = match model.screen {
        Screen::Setup(screen) => screen.on(msg),
        Screen::Scanning(screen) => screen.on(msg),
        Screen::Findings(screen) => screen.on(msg),
        Screen::Absolving(screen) => screen.on(msg),
        Screen::Finished(screen) => screen.on(msg),
    };
    (Model { screen }, commands)
}
