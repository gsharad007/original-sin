//! Importing the photos that were fetched, as from Google Drive or a phone.

use std::path::{Path, PathBuf};

use super::{App, Cmd, Tab};
use crate::model::{self as merge, Screen, Side};

impl App {
    /// Whether an import has got past choosing what to import.
    pub(super) const fn is_importing(&self) -> bool {
        !matches!(self.merge.screen, Screen::Setup(_) | Screen::Finished(_))
    }

    /// Imports the photos in this folder, in place of the import that has
    /// finished; one under way is left alone, saying where the photos are.
    pub(super) fn use_source(&mut self, folder: PathBuf) -> Vec<Cmd> {
        if self.is_importing() {
            self.import_later(&folder);
            return Vec::new();
        }
        self.tab = Tab::Import;
        let is_over = matches!(self.merge.screen, Screen::Finished(_));
        let restart = is_over.then(|| self.merge_step(merge::Msg::Restart));
        let picked = self.merge_step(merge::Msg::Picked(Side::Takeout, folder));
        restart.into_iter().flatten().chain(picked).collect()
    }

    /// Says where the photos are, after what is already said.
    fn import_later(&mut self, folder: &Path) {
        let told = self.library.notice.take().map(|told| format!("{told} ")).unwrap_or_default();
        let later = format!("Once this import is over, import {}.", folder.display());
        self.library.notice = Some(told + &later);
    }
}
