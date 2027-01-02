//! The screen's colours, which photos are turned into before they are shown.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, PoisonError};

use eframe::egui;
use sin_imaging::colour;

use super::{Loader, detach};
use crate::app::library::colours::Colours;

/// What photos are turned into, nothing for sRGB, or why it cannot be told.
pub(super) type Turned = Result<Option<Arc<colour::Screen>>, String>;

impl Loader {
    /// Shows photos in these colours once what the screen makes of them is
    /// worked out, away from the window as it may take a file's reading.
    /// Then says, once, whether they can be used. Pictures on their way in
    /// the old colours are let through.
    pub(in crate::shell) fn set_colours(
        &mut self,
        colours: &Colours,
        ctx: &egui::Context,
    ) -> Option<Result<(), String>> {
        if self.colours != *colours {
            colours.clone_into(&mut self.colours);
            self.screen = Some(worked_out(colours.clone(), ctx.clone()));
        }
        let screen = self.screen.as_ref()?.try_recv().ok()?;
        let used = screen.as_ref().map(|_| ()).map_err(Clone::clone);
        *self.shared.screen.lock().unwrap_or_else(PoisonError::into_inner) = screen.ok().flatten();
        Some(used)
    }
}

/// Where what the screen makes of these colours arrives.
fn worked_out(colours: Colours, ctx: egui::Context) -> Receiver<Turned> {
    let (sender, screen) = channel();
    detach(move || {
        // WHY: other colours chosen since leave no one to hear of these
        drop(sender.send(screen_of(&colours).map(|screen| screen.map(Arc::new))));
        ctx.request_repaint();
    });
    screen
}

/// What sRGB is turned into for a screen showing these colours.
fn screen_of(colours: &Colours) -> Result<Option<colour::Screen>, String> {
    match colours {
        Colours::Standard => Ok(None),
        Colours::Wide => colour::Screen::display_p3().map(Some),
        Colours::Profile(file) => {
            let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
            colour::Screen::from_profile(&bytes).map(Some)
        }
    }
}
