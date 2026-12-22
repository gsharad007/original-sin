//! The pointer moved by keys: over the photo while a tool is in hand, and
//! wherever else a thing is placed rather than clicked.

use eframe::egui::{
    Color32, Context, Event, Id, Key, LayerId, Modifiers, Order, PointerButton, Pos2, RawInput,
    Rect, Stroke, Vec2,
};

use super::struck::Struck;
use crate::view::widgets::cross;

/// How far one press moves, as a part of the shorter side, alone and with
/// Shift.
const STEP: f32 = 0.01;
const FAR: f32 = 0.1;

/// Where the pointer may be moved by keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Surface {
    pub space: Rect,
    /// Whether things are dragged on it: Space then presses and, pressed
    /// again, lets go.
    pub drags: bool,
    /// Whether the keys work at once, not only once its letters are typed.
    pub always: bool,
}

#[derive(Default)]
pub(super) struct Pointer {
    offered: Option<Surface>,
    /// Whether a surface was gone to by its letters.
    entered: bool,
    at: Option<Pos2>,
    held: bool,
    /// The press to let go of in the next frame.
    release: Option<(Pos2, PointerButton)>,
}

const fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
}

impl Pointer {
    pub(super) const fn withdraw(&mut self) {
        self.offered = None;
    }

    pub(super) const fn offer(&mut self, surface: Surface) {
        self.offered = Some(surface);
    }

    /// Lets go of the last press, and gives way to a pointer moved by hand.
    pub(super) fn settle(&mut self, input: &mut RawInput) {
        self.give_way(input);
        let release = self.release.take();
        input.events.extend(release.map(|(at, which)| button(at, which, false)));
        if self.offered.is_none() {
            self.entered = false;
            self.at = None;
        }
    }

    fn give_way(&mut self, input: &mut RawInput) {
        let by_hand = |event: &Event| matches!(event, Event::PointerMoved(_));
        if input.events.iter().any(by_hand) {
            let held = self.at.take().filter(|_| std::mem::take(&mut self.held));
            input.events.extend(held.map(|at| button(at, PointerButton::Primary, false)));
        }
    }

    /// Clicks at `at`, letting go in the next frame.
    pub(super) fn click(&mut self, (at, which): (Pos2, PointerButton), input: &mut RawInput) {
        input.events.extend([Event::PointerMoved(at), button(at, which, true)]);
        self.release = Some((at, which));
    }

    /// Goes to the surface in this space, if there is one.
    pub(super) fn enter(&mut self, space: Rect) -> bool {
        let there = self.offered.is_some_and(|surface| surface.space == space);
        self.entered |= there;
        self.at = if there { Some(space.center()) } else { self.at };
        there
    }

    /// Whether the key moved the pointer or pressed with it.
    pub(super) fn takes(&mut self, key: Struck, input: &mut RawInput) -> bool {
        let there = |surface: &Surface| key.plain() && (surface.always || self.entered);
        let Some(surface) = self.offered.filter(there) else { return false };
        match key.key {
            Key::Space => self.press(surface, input),
            Key::Escape => return std::mem::take(&mut self.entered),
            _ => return self.moved(surface, key).map(|to| input.events.push(to)).is_some(),
        }
        true
    }

    /// Moves the pointer the way an arrow key points.
    fn moved(&mut self, surface: Surface, key: Struck) -> Option<Event> {
        let far = if key.modifiers.shift { FAR } else { STEP } * surface.space.size().min_elem();
        let from = self.at.unwrap_or_else(|| surface.space.center());
        let to = surface.space.clamp(from + way(key.key)? * far);
        self.at = Some(to);
        Some(Event::PointerMoved(to))
    }

    fn press(&mut self, surface: Surface, input: &mut RawInput) {
        let at = *self.at.get_or_insert_with(|| surface.space.center());
        if !surface.drags {
            return self.click((at, PointerButton::Primary), input);
        }
        self.held = !self.held;
        let press = button(at, PointerButton::Primary, self.held);
        input.events.extend([Event::PointerMoved(at), press]);
    }

    /// A cross where the keys have the pointer.
    pub(super) fn paint(&self, ctx: &Context) {
        let Some(at) = self.at.filter(|_| self.offered.is_some()) else { return };
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("pointer")));
        let arm = if self.held { 6.0 } else { 10.0 };
        cross(&painter, (at, arm), Stroke::new(4.0, Color32::BLACK));
        cross(&painter, (at, arm), Stroke::new(2.0, Color32::WHITE));
    }
}

const fn way(key: Key) -> Option<Vec2> {
    match key {
        Key::ArrowLeft => Some(Vec2::new(-1.0, 0.0)),
        Key::ArrowRight => Some(Vec2::new(1.0, 0.0)),
        Key::ArrowUp => Some(Vec2::new(0.0, -1.0)),
        Key::ArrowDown => Some(Vec2::new(0.0, 1.0)),
        _ => None,
    }
}
