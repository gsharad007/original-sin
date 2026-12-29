mod absolving;
mod brings;
mod bucket;
mod command;
mod findings;
mod finished;
mod message;
mod preview;
mod scanning;
mod setup;
mod tally;
mod under_way;

pub use absolving::Absolving;
pub use brings::Brings;
pub use bucket::{Bucket, Filter, Stance};
pub use command::{Beside, Cmd, ScanRequest, Side};
pub use findings::gains_of;
pub use findings::{Commit, Findings, Told};
pub use finished::{Finished, Summary};
pub use message::{Msg, ScanEnd, Seen};
pub use preview::{Looks, Preview, is_drawn_as_it_is, is_previewable};
pub use scanning::Scanning;
pub use setup::Setup;
pub use tally::Tally;
pub use under_way::UnderWay;

/// The merge's screen, each holding its own state.
#[derive(Debug)]
pub enum Screen {
    /// Choosing the library, the Takeout and how to copy.
    Setup(Setup),
    /// Scanning both folders.
    Scanning(Scanning),
    /// What the scan found, and the user's choices for files in doubt.
    Findings(Box<Findings>),
    /// Copying files into the library.
    Absolving(Absolving),
    /// What the copying did.
    Finished(Finished),
}

/// The merge's whole state.
#[derive(Debug)]
pub struct Model {
    /// The screen shown.
    pub screen: Screen,
}

impl Default for Model {
    fn default() -> Self {
        Self { screen: Screen::Setup(Setup::new()) }
    }
}

impl Model {
    /// A merge showing this screen.
    #[must_use]
    pub const fn new(screen: Screen) -> Self {
        Self { screen }
    }

    /// The setup of the merge shown, to go back to.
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

    /// Answers a message, returning the commands it gives.
    pub fn step(&mut self, msg: Msg) -> Vec<Cmd> {
        let (next, commands) = update(std::mem::take(self), msg);
        *self = next;
        commands
    }
}

/// The state after a message, and the commands it gives.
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
