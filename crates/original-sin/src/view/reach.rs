//! Every control without a pointer. G puts letters on all there is to
//! click, and typing them clicks it; with Shift, they right-click it.
//! Things keep their places, so they keep their letters too. Where a tool
//! works on the photo itself, the arrow keys move the pointer and Space
//! presses. Enter does what the stressed button does.

mod names;
mod pointer;
#[cfg(test)]
mod probe;
mod sliders;
mod struck;

use std::collections::HashSet;

use eframe::egui::{self, Context, Event, Id, Key, Plugin, PointerButton, RawInput, Rect, Ui};

use names::{Frame, Target, targets};
use pointer::Pointer;
pub(crate) use pointer::Surface;
#[cfg(test)]
pub(super) use probe::{letters, letters_at};
use sliders::Sliders;
pub(crate) use sliders::follow_slider;
use struck::{Desk, Struck, leave_field};

/// How many frames a menu or dialog has to open in before its letters are
/// no longer waited for.
const PATIENCE: u8 = 3;

#[derive(Default)]
pub(crate) struct Reach {
    /// The letters typed so far, while letters show.
    typed: Option<String>,
    targets: Vec<Target>,
    /// Frames left to show the letters of what the last click opens, and
    /// what was open before it.
    following: u8,
    before: HashSet<Id>,
    /// Spaces whose contents come and go, lettered after all else.
    late: Vec<Rect>,
    /// The stressed button, which Enter clicks.
    primary: Option<Rect>,
    sliders: Sliders,
    pointer: Pointer,
}

/// Puts the letters at hand, once.
pub(crate) fn install(ctx: &Context) {
    if ctx.plugin_opt::<Reach>().is_none() {
        ctx.add_plugin(Reach::default());
    }
}

fn tell(ui: &Ui, what: impl FnOnce(&mut Reach)) {
    let _known: Option<()> = ui.ctx().with_plugin(what);
}

/// Says that what is in `space` comes and goes, so that it does not change
/// the letters of what stays.
pub(crate) fn late(ui: &Ui, space: Rect) {
    tell(ui, |reach| reach.late.push(space));
}

/// Makes this the button that Enter clicks.
pub(crate) fn primary(ui: &Ui, button: &egui::Response) {
    let space = button.enabled().then_some(button.interact_rect);
    tell(ui, |reach| reach.primary = space.or(reach.primary));
}

/// Lets the arrow keys and Space stand in for the pointer on `surface`.
pub(crate) fn surface(ui: &Ui, surface: Surface) {
    tell(ui, |reach| reach.pointer.offer(surface));
}

/// Whether keys go to a text field, and not to the app.
pub(crate) fn typing(ctx: &Context) -> bool {
    ctx.text_edit_focused()
}

impl Plugin for Reach {
    fn debug_name(&self) -> &'static str {
        "reach"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        self.pointer.settle(input);
        leave_field(ctx, input);
        let mut events = std::mem::take(&mut input.events);
        let mut desk = Desk { ctx, input };
        events.retain(|event| !self.takes(event, &mut desk));
        events.append(&mut input.events);
        input.events = events;
    }

    fn on_begin_pass(&mut self, _ui: &mut Ui) {
        self.late.clear();
        self.primary = None;
        self.pointer.withdraw();
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        self.follow(ui.ctx());
        if let Some(typed) = &self.typed {
            self.targets = targets(ui.ctx(), &self.late);
            names::paint(ui.ctx(), &self.targets, typed);
        }
        self.pointer.paint(ui.ctx());
    }
}

impl Reach {
    /// Whether the event was meant for the letters, the pointer or the
    /// stressed button, and nothing else should see it.
    fn takes(&mut self, event: &Event, desk: &mut Desk<'_>) -> bool {
        if matches!(event, Event::PointerButton { pressed: true, .. }) {
            self.typed = None;
        }
        match (Struck::of(event), self.typed.is_some()) {
            (Some(key), true) => self.spelled(key, desk),
            (Some(key), false) => self.called(key, desk.ctx) || self.worked(key, desk),
            (None, lettered) => lettered && matches!(event, Event::Text(_)),
        }
    }

    /// G asks for the letters, or Ctrl+G from a text field too.
    fn called(&mut self, key: Struck, ctx: &Context) -> bool {
        let called = key.key == Key::G && key.modifiers.command_only();
        let called = called || (key.bare(Key::G) && !typing(ctx));
        self.typed = called.then(String::new);
        called
    }

    /// The keys that stand in for the pointer, unless what has the keyboard
    /// or a menu wants them.
    fn worked(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
        let free = !desk.ctx.egui_wants_keyboard_input();
        let alone = !desk.ctx.any_popup_open();
        (free && self.stressed(key, desk))
            || (free && alone && self.pointer.takes(key, desk.input))
            || (alone && self.sliders.takes(key, desk.ctx))
    }

    /// A key while the letters show: a letter goes on, and any other key
    /// hides them and does what it always does.
    fn spelled(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
        let before = self.typed.take().unwrap_or_default();
        let Some(letter) = key.letter() else { return key.key == Key::Escape };
        let typed = format!("{before}{letter}");
        match self.targets.iter().find(|target| target.name == typed).cloned() {
            Some(target) => self.choose((&target, key.modifiers.shift), desk),
            None => self.typed = Some(self.begun(typed)),
        }
        true
    }

    /// What was typed, if anything's letters begin so; else nothing.
    fn begun(&self, typed: String) -> String {
        let begun = self.targets.iter().any(|target| target.name.starts_with(&typed));
        if begun { typed } else { String::new() }
    }

    /// Clicks the target, or gives it the keys if it is typed in or slid.
    fn choose(&mut self, (target, aside): (&Target, bool), desk: &mut Desk<'_>) {
        (self.before, self.following) = (names::above(desk.ctx, Frame::Drawn), PATIENCE);
        let which = if aside { PointerButton::Secondary } else { PointerButton::Primary };
        if aside || !target.held {
            self.pointer.click((target.space.center(), which), desk.input);
        } else if !self.pointer.enter(target.space) {
            desk.ctx.memory_mut(|memory| memory.request_focus(target.id));
        }
    }

    /// Enter clicks the stressed button, but not by being held down.
    fn stressed(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
        let button = self.primary.filter(|_| key.bare(Key::Enter));
        if let Some(space) = button.filter(|_| !key.repeat) {
            self.pointer.click((space.center(), PointerButton::Primary), desk.input);
        }
        button.is_some()
    }

    /// Shows the letters of a menu or dialog that the last click opened.
    fn follow(&mut self, ctx: &Context) {
        let Some(left) = self.following.checked_sub(1) else { return };
        self.following = left;
        ctx.request_repaint();
        let opened = !names::above(ctx, Frame::Drawing).is_subset(&self.before);
        if opened && !ctx.egui_wants_keyboard_input() {
            self.typed = Some(String::new());
            self.following = 0;
        }
    }
}
