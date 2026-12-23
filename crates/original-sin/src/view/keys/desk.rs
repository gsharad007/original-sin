//! From one key to its command: the nearest place on screen that has one,
//! and whether the key alone is it or begins a sequence.

use eframe::egui::{Context, Event, Key, Modifiers};

use super::places::places;
use super::{Struck, Taken, board, follows, held, keymap};
use crate::app::keymap::Keymap;
use crate::app::{App, Msg};
use crate::view::commands::{self, Command, Does, Place};
use crate::view::reach;

/// The keys that a slider or button that has the keyboard answers itself.
const OWN: [Key; 6] =
    [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Space, Key::Enter];

/// Where keys are answered: the app as it is now, and which commands
/// apply.
pub(super) struct Desk<'a> {
    pub app: &'a App,
    pub ctx: &'a Context,
    pub places: Vec<Place>,
    /// Whether a photo was sorted in this frame.
    sorted: bool,
}

/// What a key came to.
enum Found {
    Command(Place, &'static Command),
    /// The beginning of a sequence.
    Begun,
    Nothing,
}

impl<'a> Desk<'a> {
    pub(super) fn new(app: &'a App, ctx: &'a Context) -> Self {
        Self { app, ctx, places: places(app, ctx), sorted: false }
    }

    /// Does what the events that are commands say; what is left for others.
    pub(super) fn answered(&mut self, events: Vec<Event>, picked: &mut Vec<Msg>) -> Vec<Event> {
        let typing = reach::typing(self.ctx);
        let mut took = false;
        let mut goes = |event: &Event| {
            let said = struck(event, typing).and_then(|key| self.strike(key, typing));
            took |= said.is_some();
            let echo = took && !typing && matches!(event, Event::Text(_));
            said.map(|msgs| picked.extend(msgs)).is_none() && !echo
        };
        events.into_iter().filter(|event| goes(event)).collect()
    }

    /// What one key says, or none if it is not for the app.
    fn strike(&mut self, key: Struck, typing: bool) -> Option<Vec<Msg>> {
        let nudged = held::nudged(self, key);
        if nudged.is_some() {
            return nudged;
        }
        let before = board(self.ctx, |board| std::mem::take(&mut board.typed));
        let elsewhere = before.is_empty() && self.goes_elsewhere(key, typing);
        (!elsewhere).then(|| self.go_on(&before, key)).flatten()
    }

    /// What a key says after those of a sequence so far.
    fn go_on(&mut self, before: &str, key: Struck) -> Option<Vec<Msg>> {
        let typed = format!("{before} {}", key.name()).trim_start().to_owned();
        match self.find(&typed, key) {
            Found::Command(place, command) => Some(self.done((place, command), key)),
            Found::Begun => Some(self.begun(typed)),
            Found::Nothing => (!before.is_empty()).then(Vec::new),
        }
    }

    /// Whether what has the keyboard answers the key itself.
    fn goes_elsewhere(&self, key: Struck, typing: bool) -> bool {
        let own = OWN.contains(&key.key) && self.ctx.egui_wants_keyboard_input();
        (own && key.plain()) || (typing && !key.is_chord())
    }

    fn begun(&self, typed: String) -> Vec<Msg> {
        let now = self.ctx.input(|input| input.time);
        board(self.ctx, |board| (board.typed, board.since) = (typed, now));
        Vec::new()
    }

    /// The command with these keys in the nearest place that has one.
    fn find(&self, typed: &str, key: Struck) -> Found {
        let keymap = keymap(self.ctx);
        if let Some((place, command)) = self.exactly(typed, &keymap) {
            return Found::Command(place, command);
        }
        let moves = self.places.contains(&Place::Moves).then(|| moving(key, &keymap)).flatten();
        let moves = moves.map_or(Found::Nothing, |command| Found::Command(Place::Moves, command));
        if self.begins(typed, &keymap) { Found::Begun } else { moves }
    }

    fn begins(&self, typed: &str, keymap: &Keymap) -> bool {
        let mut there = commands::all().filter(|(place, _)| self.places.contains(place));
        there.any(|(_, command)| follows(command, keymap, typed).next().is_some())
    }

    fn exactly(&self, typed: &str, keymap: &Keymap) -> Option<(Place, &'static Command)> {
        let has = |command: &Command| command.keys(keymap).contains(&typed);
        self.places.iter().find_map(|&place| {
            let there = commands::all().filter(|(other, _)| *other == place);
            let mut there = there.filter(|(_, command)| has(command));
            there.find(|(_, command)| place != Place::Hand || !self.is_idle(command))
        })
    }

    /// Whether the command has nothing to do now. With no tool in hand its
    /// keys are those of the photo under it.
    fn is_idle(&self, command: &Command) -> bool {
        matches!(command.does, Does::Several(says) if says(&self.app.library).is_empty())
    }

    /// Does the command: at once, or by telling what is on screen.
    fn done(&mut self, found: (Place, &'static Command), key: Struck) -> Vec<Msg> {
        let (place, command) = found;
        // WHY: one choice a frame, so two keys at once do not sort two photos
        let again = place == Place::Sorting && std::mem::replace(&mut self.sorted, true);
        if again || (key.repeat && !place.repeats()) {
            return Vec::new();
        }
        self.tell(command, key);
        let sheet = command.id == "app.keys";
        if sheet { vec![Msg::Keys(!self.app.keys)] } else { command.msgs(&self.app.library) }
    }

    /// Tells what is on screen of the commands it answers.
    fn tell(&self, command: &Command, key: Struck) {
        match command.does {
            Does::Here => board(self.ctx, |board| board.here.push(Taken::by(command.id, key))),
            Does::Go(way) => reach::go(self.ctx, way),
            Does::Slide(slide) => held::hold(self, slide, key.key),
            Does::List(_) => reach::enter_list(self.ctx),
            Does::Say(_) | Does::Several(_) => {}
        }
    }
}

/// The key an event is, those the system makes a copy or paste of too.
fn struck(event: &Event, typing: bool) -> Option<Struck> {
    let key = match event {
        Event::Copy => Key::C,
        Event::Cut => Key::X,
        Event::Paste(_) => Key::V,
        other => return Struck::of(other),
    };
    (!typing).then_some(Struck { key, modifiers: Modifiers::COMMAND, repeat: false })
}

/// The move this key makes when Shift or Ctrl is left out.
fn moving(key: Struck, keymap: &Keymap) -> Option<&'static Command> {
    let bare = Struck { modifiers: Modifiers::NONE, ..key }.name();
    let moves = commands::all().filter(|(place, _)| *place == Place::Moves);
    let mut moves = moves.map(|(_, command)| command).filter(|_| !key.modifiers.alt);
    moves.find(|command| command.keys(keymap).contains(&bare.as_str()))
}
