//! The library in the browsers of the phones and computers at home, and
//! the photos they send.
//!
//! It is off until it is switched on, and then on each time the app is.
//! What is sent waits until it is imported like any other folder, so
//! nothing goes into the library without a look at it.

use std::path::PathBuf;

mod step;

/// The way in, while there is one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doorway {
    /// The code to type, as it is kept.
    pub code: String,
    /// The code with its gap, as it is read out.
    pub spelled: String,
    /// What to type into a browser; none while this computer is on no
    /// network at home.
    pub address: Option<String>,
    /// The address with the code in it.
    pub link: Option<String>,
    /// That link as a square to scan, row by row.
    pub square: Vec<Vec<bool>>,
}

/// Whether anyone can look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Door {
    #[default]
    Shut,
    Open(Doorway),
    /// It could not be opened, and why.
    Stuck(String),
}

#[derive(Debug, Default)]
pub struct Home {
    /// Whether the dialog is open.
    pub asking: bool,
    /// Whether the devices at home may look, which is kept.
    pub on: bool,
    /// The code they were given last, which is kept.
    pub code: String,
    pub door: Door,
    /// How many files they sent that have not been imported.
    pub waiting: usize,
}

#[derive(Debug)]
pub enum Msg {
    Ask,
    Close,
    Switch(bool),
    /// Shut out everyone, and give a new code.
    NewCode,
    Opened(Result<Doorway, String>),
    /// A device looks through the photos.
    Looked,
    /// So many files wait to be imported.
    Waiting(usize),
    /// Import what waits.
    Import,
    /// What waited is in this folder now, or could not be put there.
    Gathered(Result<PathBuf, String>),
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Cmd {
    /// Let in those who know this code, or a new one if it is empty.
    Open(String),
    Shut,
    /// Show the library as it is now, unless that was only just done.
    Show,
    /// Count what waits.
    Count,
    /// Put what waits into a folder to import from.
    Gather,
}

/// What it asks of the rest of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Import(PathBuf),
    Say(String),
}

impl Home {
    /// Opens the door again as the window opens, if it was open.
    pub fn start(&self) -> Option<Cmd> {
        self.on.then(|| Cmd::Open(self.code.clone()))
    }

    pub fn on(&mut self, msg: Msg) -> (Option<Cmd>, Effect) {
        match msg {
            Msg::Gathered(gathered) => (None, self.gathered(gathered)),
            Msg::Waiting(count) => (None, self.count(count)),
            Msg::Opened(opened) => (self.opened(opened), Effect::None),
            other => (self.ask(&other), Effect::None),
        }
    }

    fn ask(&mut self, msg: &Msg) -> Option<Cmd> {
        match msg {
            Msg::Ask | Msg::Close => self.show(matches!(msg, Msg::Ask)),
            Msg::Switch(on) => Some(self.switch(*on)),
            Msg::NewCode => self.on.then(|| Cmd::Open(String::new())),
            Msg::Looked => Some(Cmd::Show),
            Msg::Import => (self.waiting > 0).then_some(Cmd::Gather),
            Msg::Waiting(_) | Msg::Gathered(_) | Msg::Opened(_) => None,
        }
    }

    fn show(&mut self, asking: bool) -> Option<Cmd> {
        self.asking = asking;
        asking.then_some(Cmd::Count)
    }

    fn switch(&mut self, on: bool) -> Cmd {
        self.on = on;
        self.door = Door::Shut;
        if on { Cmd::Open(self.code.clone()) } else { Cmd::Shut }
    }

    /// Shows the library once the door is open, unless it was shut again
    /// meanwhile.
    fn opened(&mut self, opened: Result<Doorway, String>) -> Option<Cmd> {
        if !self.on {
            return Some(Cmd::Shut);
        }
        self.door = opened.map_or_else(Door::Stuck, Door::Open);
        let Door::Open(doorway) = &self.door else { return None };
        self.code.clone_from(&doorway.code);
        Some(Cmd::Show)
    }

    /// Says so when more have arrived.
    fn count(&mut self, waiting: usize) -> Effect {
        let more = waiting > std::mem::replace(&mut self.waiting, waiting);
        if more && !self.asking { Effect::Say(told(waiting)) } else { Effect::None }
    }

    fn gathered(&mut self, gathered: Result<PathBuf, String>) -> Effect {
        self.asking = false;
        match gathered {
            Ok(folder) => Effect::Import(folder),
            Err(why) => Effect::Say(format!("Could not take in what phones sent: {why}")),
        }
    }
}

/// How much waits to be imported.
#[must_use]
pub(crate) fn told(waiting: usize) -> String {
    match waiting {
        0 => "Nothing sent from a phone waits.".to_owned(),
        1 => "1 file sent from a phone waits to be imported.".to_owned(),
        _ => format!("{} files sent from phones wait to be imported.", crate::text::count(waiting)),
    }
}

#[cfg(test)]
mod tests;
