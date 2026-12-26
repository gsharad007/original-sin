//! What the app does when a phone at home looks or sends something.

use std::path::PathBuf;

use super::{Effect, Msg};
use crate::app::{App, Cmd, Msg as AppMsg, Tab};
use crate::model::{Msg as Merge, Screen};

impl App {
    pub(in crate::app) fn home_step(&mut self, msg: Msg) -> Vec<Cmd> {
        if matches!(msg, Msg::Import) && self.is_importing() {
            return self.one_at_a_time();
        }
        let (command, effect) = self.home.on(msg);
        let mut commands = self.home_effect(effect);
        commands.extend(command.map(Cmd::Home));
        commands
    }

    fn home_effect(&mut self, effect: Effect) -> Vec<Cmd> {
        match effect {
            Effect::None => {}
            Effect::Say(said) => self.library.notice = Some(said),
            Effect::Import(folder) => return self.import_sent(folder),
        }
        Vec::new()
    }

    /// Whether an import has got past choosing what to import.
    const fn is_importing(&self) -> bool {
        !matches!(self.merge.screen, Screen::Setup(_) | Screen::Finished(_))
    }

    /// Shows the import that has to end before another can begin.
    fn one_at_a_time(&mut self) -> Vec<Cmd> {
        self.library.notice = Some("Finish or cancel this import first.".to_owned());
        self.home.asking = false;
        self.switch(Tab::Import)
    }

    fn import_sent(&mut self, folder: PathBuf) -> Vec<Cmd> {
        self.phone.hand_over(folder.clone());
        let mut commands = self.merge_step(Merge::Restart);
        commands.extend(self.step(AppMsg::UseSource(folder)));
        commands
    }
}
