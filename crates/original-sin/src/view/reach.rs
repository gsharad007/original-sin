//! Every control without a pointer. One key goes from panel to panel, and
//! the arrows go about in one. Another puts letters on all there is to
//! click, and typing them clicks it; with Shift, they right-click it.
//! Things keep their places, so they keep their letters too. Where a tool
//! works on the photo itself, the arrow keys move the pointer and Space
//! presses. Enter does what the stressed button does.

mod names;
mod panels;
mod pointer;
#[cfg(test)]
mod probe;
mod spelled;
mod struck;
mod turns;

use std::collections::HashSet;

use eframe::egui::{self, Context, Event, Id, Key, Plugin, RawInput, Rect, Ui};

use names::{Frame, Target};
use panels::Panels;
pub(crate) use panels::panel;
use pointer::Pointer;
pub(crate) use pointer::Surface;
#[cfg(test)]
pub(super) use probe::{letters, letters_at};
pub(crate) use struck::Struck;
use struck::{Desk, leave_field};
use turns::Turns;

use super::commands::{self, Does, Place, Way};
use super::keys;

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
    panels: Panels,
    pointer: Pointer,
    turns: Turns,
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

/// Says that photos or the map fill what the panels leave.
pub(crate) fn photos(ui: &Ui) {
    tell(ui, |reach| reach.panels.drew_photos());
}

/// Says where the list of collections is.
pub(crate) fn list(ui: &Ui, space: Rect) {
    tell(ui, |reach| reach.panels.drew_list(space));
}

/// Goes to the first row of the list of collections once it is drawn.
pub(crate) fn enter_list(ctx: &Context) {
    let _known: Option<()> = ctx.with_plugin(|reach: &mut Reach| reach.panels.enter_list());
}

/// Scrolls to what the keys went to, if it is in what was drawn here.
pub(crate) fn follow(ui: &Ui) {
    tell(ui, |reach| reach.panels.follow(ui));
}

/// Shows the letters, or goes to another panel.
pub(crate) fn go(ctx: &Context, way: Way) {
    let _known: Option<()> = ctx.with_plugin(|reach: &mut Reach| reach.go(ctx, way));
}

/// Whether keys go to a text field, and not to the app.
pub(crate) fn typing(ctx: &Context) -> bool {
    ctx.text_edit_focused()
}

/// Where the key goes about the window, if it does.
fn way(key: Struck, ctx: &Context) -> Option<Way> {
    let (name, keymap) = (key.name(), keys::keymap(ctx));
    let ways = commands::all().filter(|(place, _)| *place == Place::Everywhere);
    let mut ways = ways.filter(|(_, command)| command.keys(&keymap).contains(&name.as_str()));
    ways.find_map(|(_, command)| if let Does::Go(way) = command.does { Some(way) } else { None })
}

impl Plugin for Reach {
    fn debug_name(&self) -> &'static str {
        "reach"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        self.turns.take(ctx, input);
        self.pointer.settle(input);
        if leave_field(ctx, input) {
            self.panels.leave();
        }
        self.sift(ctx, input);
    }

    fn on_begin_pass(&mut self, _ui: &mut Ui) {
        self.late.clear();
        self.primary = None;
        self.pointer.withdraw();
        self.panels.begin();
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        self.follow(ui.ctx());
        self.letter(ui.ctx());
        self.pointer.paint(ui.ctx());
        self.panels.end(ui.ctx());
        self.turns.end(ui.ctx());
    }
}

impl Reach {
    /// Takes what is meant for it out of the input, and puts in the clicks
    /// that stands for.
    fn sift(&mut self, ctx: &Context, input: &mut RawInput) {
        let mut events = std::mem::take(&mut input.events);
        let mut desk = Desk { ctx, input };
        events.retain(|event| !self.takes(event, &mut desk));
        events.append(&mut input.events);
        input.events = events;
    }

    /// Whether the event was meant for the letters, the pointer or the
    /// stressed button, and nothing else should see it.
    fn takes(&mut self, event: &Event, desk: &mut Desk<'_>) -> bool {
        if matches!(event, Event::PointerButton { pressed: true, .. }) {
            self.typed = None;
            self.panels.leave();
        }
        match (Struck::of(event), self.typed.is_some()) {
            (Some(key), true) => self.spelled(key, desk),
            (Some(key), false) => self.pressed(key, desk),
            (None, lettered) => lettered && matches!(event, Event::Text(_)),
        }
    }

    fn pressed(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
        let ctx = desk.ctx;
        !keys::begun(ctx)
            && (keys::hear(ctx, key) || self.called(key, ctx) || self.worked(key, desk))
    }

    /// The keys that ask for the letters or another panel. In a text field
    /// they are those that type nothing, and in menus and dialogs Tab goes
    /// from one thing to the next.
    fn called(&mut self, key: Struck, ctx: &Context) -> bool {
        let over = !names::above(ctx, Frame::Drawn).is_empty();
        let turns = !over && !typing(ctx);
        let way = way(key, ctx).filter(|way| match way {
            Way::Letters => !typing(ctx) || key.is_chord(),
            Way::Panel(_) => turns || (!over && key.key != Key::Tab),
        });
        way.map(|way| self.go(ctx, way)).is_some()
    }

    fn go(&mut self, ctx: &Context, way: Way) {
        match way {
            Way::Letters => self.typed = Some(String::new()),
            Way::Panel(steps) => self.panels.turn(ctx, steps),
        }
    }

    /// The keys that stand in for the pointer, unless what has the keyboard
    /// or a menu wants them.
    fn worked(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
        let free = !desk.ctx.egui_wants_keyboard_input();
        let alone = !desk.ctx.any_popup_open();
        (free && self.stressed(key, desk))
            || (free && alone && self.pointer.takes(key, desk.input))
            || (alone && !typing(desk.ctx) && self.about(key, desk.ctx))
    }

    /// Going about in a panel; not in what lies over the window.
    fn about(&mut self, key: Struck, ctx: &Context) -> bool {
        ctx.memory(|memory| memory.top_modal_layer().is_none()) && self.panels.takes(key, ctx)
    }
}
