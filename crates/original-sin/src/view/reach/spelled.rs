//! The letters as they are typed, and the clicks they and Enter stand for.

use eframe::egui::{Context, Key, PointerButton};

use super::Reach;
use super::names::{self, Frame, Target};
use super::struck::{Desk, Struck};

/// How many frames a menu or dialog has to open in before its letters are
/// no longer waited for.
const PATIENCE: u8 = 3;

impl Reach {
    /// A key while the letters show: a letter goes on, and any other key
    /// hides them and does what it always does.
    pub(super) fn spelled(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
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
    pub(super) fn stressed(&mut self, key: Struck, desk: &mut Desk<'_>) -> bool {
        let button = self.primary.filter(|_| key.bare(Key::Enter));
        if let Some(space) = button.filter(|_| !key.repeat) {
            self.pointer.click((space.center(), PointerButton::Primary), desk.input);
        }
        button.is_some()
    }

    /// Draws the letters that go on from those typed.
    pub(super) fn letter(&mut self, ctx: &Context) {
        if let Some(typed) = &self.typed {
            self.targets = names::targets(ctx, &self.late);
            names::paint(ctx, &self.targets, typed);
        }
    }

    /// Shows the letters of a menu or dialog that the last click opened.
    pub(super) fn follow(&mut self, ctx: &Context) {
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
