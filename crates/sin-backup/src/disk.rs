//! Whether the disk a backup goes to is still there.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::OWN_FOLDER;

/// The disk with the backup's own folder on it.
pub(crate) struct Disk {
    own: PathBuf,
    made: Made,
    /// Whether it was gone once: it may be back, without what was copied.
    was_gone: AtomicBool,
}

/// Whether a folder is there, and when it was made if the disk tells:
/// another by its name was made at another time.
type Made = (bool, Option<SystemTime>);

impl Disk {
    /// The one with this backup folder, where its own folder is made.
    ///
    /// # Errors
    ///
    /// Fails with the reason when the backup folder takes no files.
    pub(crate) fn holding(backup: &Path) -> Result<Self, String> {
        let own = backup.join(OWN_FOLDER);
        fs::create_dir_all(&own)
            .map_err(|why| format!("The backup folder takes no files: {why}"))?;
        Ok(Self { made: made(&own), own, was_gone: AtomicBool::new(false) })
    }

    /// The backup's own folder.
    pub(crate) fn own(&self) -> &Path {
        &self.own
    }

    /// Whether it is gone, or was when last asked.
    pub(crate) fn is_gone(&self) -> bool {
        let is_gone = self.was_gone() || made(&self.own) != self.made;
        self.was_gone.fetch_or(is_gone, Ordering::Relaxed) || is_gone
    }

    /// Whether it was gone any time that was asked.
    pub(crate) fn was_gone(&self) -> bool {
        self.was_gone.load(Ordering::Relaxed)
    }
}

fn made(folder: &Path) -> Made {
    let there = fs::metadata(folder).ok().filter(fs::Metadata::is_dir);
    (there.is_some(), there.and_then(|there| there.created().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_that_was_gone_stays_so_even_with_another_or_itself_in_its_place() {
        let top = tempfile::tempdir().expect("temp");
        let (backup, away) = (top.path().join("backup"), top.path().join("away"));
        let mounted = || {
            let disk = Disk::holding(&backup).expect("it takes files");
            assert!(!disk.is_gone() && !disk.was_gone());
            disk
        };
        let disk = mounted();
        fs::rename(&backup, &away).expect("unplugged");
        assert!(disk.is_gone() && disk.was_gone());
        fs::rename(&away, &backup).expect("plugged in");
        assert!(disk.is_gone(), "it may lack what was copied");
        let disk = mounted();
        fs::rename(&backup, &away).expect("unplugged");
        // WHY: disks keep the time to a few milliseconds
        std::thread::sleep(std::time::Duration::from_millis(50));
        fs::create_dir_all(backup.join(OWN_FOLDER)).expect("another disk");
        assert!(disk.is_gone(), "another is there");
    }
}
