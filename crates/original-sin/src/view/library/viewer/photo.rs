//! One photo in the viewer, as sharp as the screen shows it, and those
//! either side of it made ready.

use eframe::egui::{Rect, TextureHandle, Vec2};
use sin_catalog::Entry;

use super::Drawn;
use super::closely::Closely;
use super::sharp::{self, Here};
use crate::app::library::Viewer;
use crate::gallery::{Key, Look, Showing};
use crate::view::library::picture;
use crate::view::library::tile::Scene;

impl Scene<'_> {
    /// Asks for the photos either side before the one on screen, so stepping
    /// shows them at once, as big as they will be in this `pane`. The loader
    /// works newest wish first, so the photo on screen, asked for after
    /// these, still comes first.
    pub(super) fn preload(&self, view: &Viewer, pane: Rect) {
        for at in [1, -1].into_iter().filter_map(|steps| self.library.following(view.at, steps)) {
            self.ready(&Viewer::new(at), pane);
        }
    }

    fn ready(&self, view: &Viewer, pane: Rect) {
        let Some(entry) = self.library.catalog.get(view.at) else { return };
        // WHY: only a picture of it tells how the camera was held
        let here = self.here(entry, None);
        if here.is_some() && !entry.is_video() {
            let look = Look::of(entry);
            let size = sharp::full_size(entry, &look.develop, here);
            let across = Closely::new((entry, size), view, pane, self.ui).across;
            self.gallery.want(&Key::Full(look, across));
        }
    }

    /// Draws one photo with the edits the viewer shows for it.
    pub(super) fn photo(&self, (at, view): (usize, &Viewer), pane: Rect) -> Drawn {
        let Some(entry) = self.library.catalog.get(at) else { return NOTHING };
        let playing = self.playing(at, view);
        let look = Look::with(entry, self.library.shown_develop(at));
        let here = self.here(entry, playing);
        let size = sharp::full_size(entry, &look.develop, here);
        let photo = Closely::new((entry, size), view, pane, self.ui);
        match here {
            None => return self.awaited(look, (entry, &photo)),
            Some(here) if playing.is_some() => photo.lay_whole((here, &look.develop), self.ui),
            Some(here) => self.sharpened(entry, (&photo, &look), here),
        }
        photo.drawn(self.ui)
    }

    /// Draws a photo as sharp as the screen shows it: with its pieces at its
    /// own size where it is shown larger than it fits. While its edits change
    /// what is in view is drawn so if there is time for it, else all of it
    /// only as large as there is. `here` is what there is of it until then.
    fn sharpened(&self, entry: &Entry, (photo, look): (&Closely, &Look), here: Here<'_>) {
        let is_settled = sharp::is_settled(self.library, (entry, &look.develop), self.ui);
        let budget = self.library.pace.draft_millis().filter(|_| !is_settled);
        photo.lay_whole((here, &look.develop), self.ui);
        let looks = [look, &Look::of(entry)];
        if !is_settled && photo.lay_live((self.gallery, budget), looks, self.ui) {
            return;
        }
        let across = self.gallery.draft_side(photo.across, budget);
        let newest = self.gallery.get_with_key(&Key::Full(look.clone(), across));
        let newest = newest.and_then(Here::of).unwrap_or(here);
        photo.lay_whole((newest, &look.develop), self.ui);
        if is_settled && !entry.is_video() {
            photo.lay_pieces(self.gallery, look, self.ui);
        } else if newest.recipe == &entry.meta.develop {
            photo.lay_saved(self.gallery, looks, self.ui);
        }
    }

    /// Asks for a photo there is no picture of yet, and shows that it will
    /// come.
    fn awaited(&self, look: Look, (entry, photo): (&Entry, &Closely)) -> Drawn {
        self.gallery.want(&Key::Full(look, photo.across));
        let sign = if entry.is_video() { "" } else { "\u{2026}" };
        picture::placeholder(self.ui, photo.pane.shrink(40.0), sign);
        NOTHING
    }

    /// What is here of a photo: the video's picture as it plays, else the
    /// newest of it with any edits, else its thumbnail, asked for if need be.
    fn here<'b>(
        &'b self,
        entry: &'b Entry,
        playing: Option<&'b TextureHandle>,
    ) -> Option<Here<'b>> {
        let recipe = &entry.meta.develop;
        let playing = playing.map(|texture| Here { texture, recipe, is_whole: true });
        let newest = || self.gallery.newest(&Key::Full(Look::of(entry), 0));
        let thumb = || self.gallery.get_with_key(&Key::thumb(entry));
        playing.or_else(|| newest().or_else(thumb).and_then(Here::of))
    }

    /// The picture of the video playing, if this is it.
    fn playing(&self, at: usize, view: &Viewer) -> Option<&TextureHandle> {
        let video = self.library.video_in_view();
        let is_it = |showing: &&Showing| Some(&showing.path) == video.as_ref();
        let showing = self.gallery.video.as_ref().filter(|_| at == view.at).filter(is_it);
        showing?.texture.as_ref()
    }
}

const NOTHING: Drawn = Drawn { fitted: 1.0, rect: None, size: Vec2::ZERO, turns: 0 };

#[cfg(test)]
mod tests;
