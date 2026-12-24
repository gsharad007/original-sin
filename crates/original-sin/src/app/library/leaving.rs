//! What stays when another library is opened: the settings, and the work
//! that goes on regardless.

use super::alikes::Alikes;
use super::{Cmd, Library};

impl Library {
    /// Leaves this library for another, stopping the work only it could
    /// use, and keeping the settings and the work that goes on regardless.
    pub(super) fn leave(&mut self) -> Vec<Cmd> {
        let stops = self.tasks.abandon_library_work().into_iter().map(Cmd::Stop).collect();
        *self = self.kept();
        stops
    }

    /// An empty library with this one's settings and its work under way.
    fn kept(&mut self) -> Self {
        Self {
            card: self.card.take(),
            backups: std::mem::take(&mut self.backups),
            screen: std::mem::take(&mut self.screen),
            tasks: std::mem::take(&mut self.tasks),
            templates: std::mem::take(&mut self.templates),
            codes: std::mem::take(&mut self.codes),
            video: self.video.kept(),
            retouch: self.retouch.kept(),
            faces: self.faces.kept(),
            ..self.as_set()
        }
    }

    /// An empty library shown and kept the way this one is.
    fn as_set(&self) -> Self {
        Self {
            today: self.today,
            thumb_size: self.thumb_size,
            thumb_limit: self.thumb_limit,
            large: self.large,
            by_description: self.by_description,
            separate_pairs: self.separate_pairs,
            looks: self.looks,
            arranged: self.arranged,
            write_back: self.write_back,
            copy_details: self.copy_details,
            alikes: Alikes { reading: false, ..self.alikes },
            ..Self::default()
        }
    }
}
