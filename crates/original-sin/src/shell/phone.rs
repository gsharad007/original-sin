//! Effects of copying from a phone or camera through the Windows shell:
//! the copy itself, in the background, and dropping copies once imported.

use std::path::PathBuf;

use sin_devices::portable::{self, Portable, PowerShell};
use sin_engine::Cancel;

use super::{Post, cache_folder, detach};
use crate::app::phone::{Cmd, Msg};

pub(super) fn run(command: Cmd, post: Post, stop: &mut Cancel) {
    match command {
        Cmd::Copy(device) => {
            *stop = Cancel::default();
            let stop = stop.clone();
            detach(move || post.send(Msg::Copied(copy(&device, &stop, &post))));
        }
        Cmd::Forget(folder) => detach(move || drop(portable::forget(&folder))),
        Cmd::Cancel => stop.request(),
    }
}

fn copy(device: &Portable, stop: &Cancel, post: &Post) -> Result<portable::Staged, String> {
    let told = |done, total| post.send(Msg::Progress(done, total));
    portable::stage(&PowerShell, device, &staging(device), stop, &told)
}

/// Where a device's photos wait to be imported, those on each of its cards
/// apart: two cards may each hold a photo of the same name and size.
fn staging(device: &Portable) -> PathBuf {
    staged_in(&sin_cloud::drive::safe_name(&device.storage().join(" - ")))
}

/// The folder of this name that photos wait in to be imported.
pub(super) fn staged_in(name: &str) -> PathBuf {
    cache_folder().unwrap_or_else(std::env::temp_dir).join("phones").join(name)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;
    use crate::shell::tests::{post, wait_for};

    #[test]
    fn each_device_waits_in_its_own_folder() {
        let folder = |route: &[&str]| {
            staging(&Portable::new(None, route.iter().map(|&name| name.to_owned()).collect()))
        };
        assert!(folder(&["Pixel: 8", "DCIM"]).ends_with(Path::new("phones").join("Pixel_ 8")));
        let cards = [folder(&["R5", "CF 1", "DCIM"]), folder(&["R5", "SD 2", "DCIM"])];
        assert!(cards[0].ends_with(Path::new("phones").join("R5 - CF 1")));
        assert_ne!(cards[0], cards[1], "each card is remembered on its own");
    }

    #[test]
    fn a_copy_reports_back_and_a_stop_reaches_it() {
        let (post, inbox) = post();
        let mut stop = Cancel::default();
        let pixel = Portable::new(None, vec!["No such phone".into(), "DCIM".into()]);
        run(Cmd::Copy(pixel), post.clone(), &mut stop);
        run(Cmd::Cancel, post, &mut stop);
        assert!(stop.is_requested());
        let copied = wait_for(&inbox, |msg| match msg {
            crate::app::Msg::Phone(Msg::Copied(result)) => Some(result),
            _ => None,
        });
        assert!(copied.is_err(), "there is no such phone, or no PowerShell");
    }

    #[test]
    fn imported_copies_are_dropped() {
        let (post, _inbox) = post();
        let folder = tempfile::tempdir().expect("temp");
        let staged = folder.path().join("Pixel");
        std::fs::create_dir_all(&staged).expect("mkdir");
        std::fs::write(staged.join("a.jpg"), "a").expect("write");
        run(Cmd::Forget(staged.clone()), post, &mut Cancel::default());
        let deadline = crate::shell::clock::instant() + Duration::from_secs(20);
        while staged.join("a.jpg").exists() && crate::shell::clock::instant() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!staged.join("a.jpg").exists());
    }
}
