//! A slider's key held down while the arrows or the wheel move it. All
//! that is done until the key is let go is one step to undo.

use eframe::egui::{Key, Ui};
use sin_cast::SaturatingFrom;

use super::{Desk, Struck, board};
use crate::app::library::retouch::Msg as Retouch;
use crate::app::{App, Msg};
use crate::view::commands::Slide;

/// How far one press moves, alone and with Shift.
const STEP: f32 = 1.0;
const FAR: f32 = 10.0;
/// How many points of the wheel's turn are one step.
const TURN: f32 = 8.0;

#[derive(Clone, Copy)]
pub(super) struct Held {
    slide: Slide,
    key: Key,
    pub amount: f32,
    moved: bool,
}

impl Held {
    /// The slider and where it stands, for reading.
    pub(super) fn says(&self) -> (&'static str, String) {
        (self.slide.name, format!("{:+}", self.level()))
    }

    fn level(&self) -> i8 {
        i8::saturating_from(self.amount.round())
    }

    fn move_by(&mut self, by: f32) -> Msg {
        self.amount = (self.amount + by).clamp(-100.0, 100.0);
        self.moved = true;
        Retouch::Preview((self.slide.make)(self.level())).into()
    }
}

/// Takes hold of a slider of the photo in view.
pub(super) fn hold(desk: &Desk<'_>, slide: Slide, key: Key) {
    let library = &desk.app.library;
    let photo = library.current().and_then(|at| library.catalog.get(at));
    let recipe = photo.filter(|photo| !photo.is_video()).map(|photo| &photo.meta.develop);
    let amount = recipe.map(|recipe| f32::from((slide.value)(recipe)));
    let held = amount.map(|amount| Held { slide, key, amount, moved: false });
    board(desk.ctx, |board| board.held = held);
}

/// How far a key moves what is held: up and right further, down and left
/// back.
const fn way(key: Struck) -> Option<f32> {
    let far = if key.modifiers.shift { FAR } else { STEP };
    match key.key {
        Key::ArrowUp | Key::ArrowRight => Some(far),
        Key::ArrowDown | Key::ArrowLeft => Some(-far),
        _ => None,
    }
}

/// What an arrow says while a slider is held; the held key itself, which
/// comes again and again, says nothing more.
pub(super) fn nudged(desk: &Desk<'_>, key: Struck) -> Option<Vec<Msg>> {
    board(desk.ctx, |board| {
        let held = board.held.as_mut()?;
        if held.key == key.key {
            return Some(Vec::new());
        }
        way(key).map(|by| vec![held.move_by(by)])
    })
}

/// The wheel turned while a slider is held, and letting it go.
pub(super) fn slid(app: &App, ui: &Ui) -> Option<Msg> {
    let held = board(ui.ctx(), |board| board.held)?;
    if app.library.viewer.is_some() && ui.input(|input| input.key_down(held.key)) {
        return wheeled(ui);
    }
    board(ui.ctx(), |board| board.held = None);
    held.moved.then(|| Retouch::Adjust((held.slide.make)(held.level())).into())
}

fn wheeled(ui: &Ui) -> Option<Msg> {
    let turned = ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta).y) / TURN;
    if turned.abs() < f32::EPSILON {
        return None;
    }
    board(ui.ctx(), |board| board.held.as_mut().map(|held| held.move_by(turned)))
}
