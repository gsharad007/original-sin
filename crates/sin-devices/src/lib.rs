//! Finds cameras, memory cards and phones: any mounted volume with a `DCIM`
//! folder.
//!
//! Phones over MTP show up through GVFS on Linux. On Windows they have no
//! drive letter, so they are found through the Windows shell.
#![forbid(unsafe_code)]

pub mod portable;
pub mod process;

use std::fs;
use std::path::{Path, PathBuf};

use portable::Portable;

const SEARCH_DEPTH: usize = 3;

/// A camera, memory card or phone holding photos.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Device {
    /// The name to show for it.
    pub name: String,
    /// Where its photos are.
    pub place: Place,
}

/// Where a device's photos are.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// A folder on a mounted volume, imported straight from.
    Folder(PathBuf),
    /// A phone or camera the Windows shell reaches, copied from first.
    Portable(Portable),
}

impl Device {
    /// Where the photos are, for showing.
    #[must_use]
    pub fn shown(&self) -> String {
        match &self.place {
            Place::Folder(folder) => folder.display().to_string(),
            Place::Portable(portable) => portable.shown(),
        }
    }
}

/// Folders whose children are mounted volumes, on this platform. None on
/// Windows, where volumes have drive letters instead.
#[must_use]
pub fn mount_parents() -> Vec<PathBuf> {
    if cfg!(windows) {
        return Vec::new();
    }
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    let mut parents =
        vec![PathBuf::from("/Volumes"), PathBuf::from("/mnt"), PathBuf::from("/media")];
    if !user.is_empty() {
        parents.push(Path::new("/media").join(&user));
        parents.push(Path::new("/run/media").join(&user));
    }
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        parents.push(Path::new(&runtime).join("gvfs"));
    }
    parents
}

/// Drive roots such as `E:\`, which are volumes themselves.
#[must_use]
pub fn drive_roots() -> Vec<PathBuf> {
    if cfg!(windows) {
        (b'D'..=b'Z').map(|letter| PathBuf::from(format!("{}:\\", char::from(letter)))).collect()
    } else {
        Vec::new()
    }
}

/// Every device with photos on it right now.
#[must_use]
pub fn detect() -> Vec<Device> {
    let parents = mount_parents();
    let mut found = find(parents.iter().flat_map(|parent| children(parent)).chain(drive_roots()));
    if cfg!(windows) {
        found.extend(portables(&portable::PowerShell));
    }
    found
}

/// The phones and cameras the shell reaches.
pub fn portables(shell: &dyn portable::Shell) -> Vec<Device> {
    let found = portable::find(shell, None);
    found
        .into_iter()
        .map(|(name, portable)| Device { name, place: Place::Portable(portable) })
        .collect()
}

/// The cameras, cards and phones among `volumes` and the phones the Windows
/// shell knows, each with a `DCIM` folder, by name, each place once.
pub fn find(volumes: impl IntoIterator<Item = PathBuf>) -> Vec<Device> {
    let mut found: Vec<Device> = volumes
        .into_iter()
        .filter_map(|volume| {
            let folder = dcim_in(&volume, SEARCH_DEPTH)?;
            Some(Device { name: pretty_name(&volume), place: Place::Folder(folder) })
        })
        .collect();
    found.sort();
    found.dedup_by(|a, b| a.place == b.place);
    found
}

fn children(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

fn dcim_in(folder: &Path, depth: usize) -> Option<PathBuf> {
    let found = children(folder);
    let direct =
        found.iter().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("DCIM")));
    if let Some(dcim) = direct {
        return Some(dcim.clone());
    }
    let hidden = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    (depth > 1)
        .then(|| found.iter().filter(|p| !hidden(p)).find_map(|p| dcim_in(p, depth - 1)))
        .flatten()
}

/// `mtp:host=Google_Pixel_8_1A2B` reads as `Google Pixel 8 1A2B`.
#[must_use]
pub fn pretty_name(volume: &Path) -> String {
    let raw = volume
        .file_name()
        .map_or_else(|| volume.display().to_string(), |n| n.to_string_lossy().into_owned());
    let raw = raw.split_once("host=").map_or(raw.as_str(), |(_, host)| host).to_owned();
    let tidy = raw.replace('_', " ").trim_end_matches(['\\', '/', ':']).trim().to_owned();
    if tidy.is_empty() { volume.display().to_string() } else { tidy }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Built part by part, so the path reads as Windows writes it there.
    fn folder(root: &Path, relative: &str) -> PathBuf {
        let path = relative.split('/').fold(root.to_path_buf(), |path, part| path.join(part));
        fs::create_dir_all(&path).expect("mkdir");
        path
    }

    #[test]
    fn cards_and_phones_with_a_dcim_folder_are_found() {
        let mounts = tempfile::tempdir().expect("temp");
        let card = folder(mounts.path(), "EOS_DIGITAL/DCIM");
        // WHY: Windows refuses a colon in a name, as GVFS uses on Linux
        let mtp = if cfg!(windows) { "host=Google_Pixel_8" } else { "mtp:host=Google_Pixel_8" };
        let phone = folder(mounts.path(), &format!("{mtp}/Internal shared storage/DCIM"));
        folder(mounts.path(), "USB_STICK/music");
        folder(mounts.path(), "deep/a/b/c/DCIM");
        let found = find(children(mounts.path()));
        let names: Vec<_> = found.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["EOS DIGITAL", "Google Pixel 8"]);
        assert_eq!(found[0].place, Place::Folder(card.clone()));
        assert_eq!(found[1].place, Place::Folder(phone));
        assert_eq!(found[0].shown(), card.display().to_string());
    }

    #[test]
    fn hidden_folders_are_not_searched() {
        let mounts = tempfile::tempdir().expect("temp");
        folder(mounts.path(), "CARD/.Trashes/DCIM");
        assert_eq!(find(children(mounts.path())), Vec::<Device>::new());
    }

    #[test]
    fn names_are_made_readable() {
        assert_eq!(
            pretty_name(Path::new("/run/user/1000/gvfs/mtp:host=SAMSUNG_SM-G991B")),
            "SAMSUNG SM-G991B"
        );
        assert_eq!(pretty_name(Path::new("/media/me/NIKON_D750")), "NIKON D750");
        assert_ne!(pretty_name(Path::new("/")), "");
    }

    struct OnePhone;

    impl portable::Shell for OnePhone {
        fn run(
            &self,
            _: portable::Script,
            _: &str,
            heard: &mut dyn FnMut(&str) -> bool,
        ) -> Result<(), String> {
            heard("Pixel 8\tInternal shared storage\tDCIM");
            Ok(())
        }
    }

    #[test]
    fn phones_the_windows_shell_reaches_are_listed_with_the_way_there() {
        let found = portables(&OnePhone);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Pixel 8");
        assert_eq!(found[0].shown(), "Pixel 8 \u{203a} Internal shared storage \u{203a} DCIM");
        assert!(matches!(found[0].place, Place::Portable(_)));
    }

    #[test]
    fn the_platform_lists_are_sensible() {
        assert!(mount_parents().iter().all(|p| p.is_absolute()));
        assert_eq!(drive_roots().is_empty(), !cfg!(windows));
        drop(detect());
    }
}
