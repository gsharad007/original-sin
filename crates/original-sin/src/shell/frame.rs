//! What happens each time the window is drawn.

use std::time::Duration;

use eframe::egui;

use super::{Shell, clock};
use crate::app::library::colours;
use crate::view;

/// How long taking in what background work found may hold up one frame.
const FRAME: Duration = Duration::from_millis(4);

impl Shell {
    /// Takes what came in, also while the window is minimised: work goes
    /// on, and a phone at home is still answered.
    ///
    /// As much is taken in as one frame has the time for, and the rest with
    /// the next, so that much coming in at once is no hitch.
    pub(super) fn take(&mut self, ctx: &egui::Context) {
        let has_time = clock::span(FRAME);
        let next = |shell: &Self| has_time().then(|| shell.inbox.try_recv().ok()).flatten();
        while let Some(msg) = next(self) {
            self.apply(msg, ctx);
        }
        if !has_time() {
            ctx.request_repaint();
        }
    }

    /// Draws everything, and does what was asked of it.
    pub(super) fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.gallery.tell_time(ctx.input(|input| input.time));
        self.loader.deliver(&mut self.gallery, &ctx);
        if let Some(wait) = self.gallery.until_again() {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        self.player.keep(self.app.library.video_in_view().as_deref());
        self.player.tick(&ctx, &mut self.gallery);
        for msg in view::app::show(&self.app, &self.gallery, ui) {
            self.apply(msg, &ctx);
        }
        self.look_around(&ctx);
        let root = self.app.library.root.clone();
        self.loader.request(self.gallery.take_wanted(), root.as_deref());
        self.follow_disks();
        self.keep_pictures(&ctx);
    }

    /// Has the library looked over once the window is come back to: most
    /// changes by other programs were made while it was away.
    pub(super) fn look_around(&self, ctx: &egui::Context) {
        let is_back = ctx.input(|input| input.events.contains(&egui::Event::WindowFocused(true)));
        if let Some(watcher) = self.watcher.as_ref().filter(|_| is_back) {
            // WHY: a watcher that ended is started afresh with the next library
            let _sent = watcher.send(());
        }
    }

    /// Forgets the pictures that no longer look as asked: map tiles from
    /// another server, photos in other colours.
    fn keep_pictures(&mut self, ctx: &egui::Context) {
        if self.loader.set_server(&self.app.map.server) {
            self.gallery.forget_tiles();
        }
        match self.loader.set_colours(&self.app.library.screen, ctx) {
            Some(Ok(())) => self.gallery.forget_photos(),
            Some(Err(why)) => self.apply(colours::Msg::Unusable(why).into(), ctx),
            None => {}
        }
    }

    /// Forgets the pictures of photos whose disk has come or gone.
    fn follow_disks(&mut self) {
        if self.folders != self.app.library.folders {
            self.folders.clone_from(&self.app.library.folders);
            self.gallery.forget_photos();
        }
    }
}
