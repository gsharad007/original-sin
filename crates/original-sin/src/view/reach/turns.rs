//! One key or click in each frame. What a key does depends on what the
//! one before it did, and that shows only in the next frame; so what comes
//! after it waits for that, in order.

use std::collections::HashSet;

use eframe::egui::{Context, Event, Key, RawInput};

#[derive(Default)]
pub(super) struct Turns {
    waiting: Vec<Event>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Key,
    Pointer,
}

impl Turns {
    /// Leaves in the input what is for this frame. All of it is while words
    /// are typed.
    pub(super) fn take(&mut self, ctx: &Context, input: &mut RawInput) {
        let mut events = std::mem::take(&mut self.waiting);
        events.append(&mut input.events);
        if !super::typing(ctx) {
            self.waiting = events.split_off(turn(&events, ctx.input(|i| i.keys_down.clone())));
        }
        input.events = events;
    }

    pub(super) fn end(&self, ctx: &Context) {
        if !self.waiting.is_empty() {
            ctx.request_repaint();
        }
    }
}

/// How many of the events come before the second act.
fn turn(events: &[Event], mut down: HashSet<Key>) -> usize {
    let mut last = None;
    let second = events.iter().position(|event| {
        let Some(act) = act(event, &mut down) else { return false };
        // WHY: the press and the release of a click are one act
        last.replace(act).is_some_and(|last| last == Act::Key || act == Act::Key)
    });
    second.unwrap_or(events.len())
}

/// What the event does, if it is a key or a click. A key held down that
/// comes again waits for nothing, or it would go on once let go.
fn act(event: &Event, down: &mut HashSet<Key>) -> Option<Act> {
    match *event {
        Event::Key { key, pressed: true, .. } => down.insert(key).then_some(Act::Key),
        Event::Key { key, .. } => down.take(&key).and(None),
        Event::Copy | Event::Cut | Event::Paste(_) => Some(Act::Key),
        Event::PointerButton { .. } => Some(Act::Pointer),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Modifiers, PointerButton, Pos2};

    use super::*;

    fn key(key: Key, pressed: bool) -> Event {
        let modifiers = Modifiers::NONE;
        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
    }

    fn click(pressed: bool) -> Event {
        let (pos, button) = (Pos2::ZERO, PointerButton::Primary);
        Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
    }

    fn first(events: &[Event]) -> usize {
        turn(events, HashSet::new())
    }

    #[test]
    fn a_second_key_waits_and_a_held_one_does_not() {
        let (right, x) = (key(Key::ArrowRight, true), key(Key::X, true));
        let up = key(Key::ArrowRight, false);
        assert_eq!(first(&[right.clone(), Event::Text("d".into()), up.clone(), x.clone()]), 3);
        assert_eq!(first(&[right.clone(), up, right.clone()]), 2, "pressed again");
        assert_eq!(first(&[right.clone(), right.clone(), right.clone()]), 3, "held");
        assert_eq!(turn(&[right, x], [Key::ArrowRight].into()), 2, "held from before");
        assert_eq!(first(&[Event::Copy, Event::Cut]), 1);
    }

    #[test]
    fn keys_and_clicks_keep_their_order() {
        let x = key(Key::X, true);
        assert_eq!(first(&[click(true), click(false), x.clone()]), 2);
        assert_eq!(first(&[x, click(true), click(false)]), 1);
        assert_eq!(first(&[click(true), click(false), click(true), click(false)]), 4);
    }
}
