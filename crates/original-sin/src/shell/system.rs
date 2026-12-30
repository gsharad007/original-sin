//! What the operating system says and does: the day, the user's pictures
//! and its file opener.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread;
use std::time::Duration;

use super::Post;
use crate::app::tasks;

pub(super) const fn opener() -> &'static str {
    if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// How often the opener is asked whether it could hand something on, and
/// how long apart: three seconds in all.
const ASKED: u32 = 150;
const APART: Duration = Duration::from_millis(20);

/// Opens a folder in the file manager, a file in its default app or a page
/// in the browser, or says in the status line why it did not open.
pub(super) fn open_path(path: &Path, post: &Post) {
    if let Err(why) = try_open(path) {
        post.send(tasks::Msg::Say(format!("Could not open {}: {why}.", path.display())));
    }
}

/// Hands `path` to the system's opener, which shows it in its usual app.
pub(super) fn try_open(path: &Path) -> Result<(), String> {
    hand_to(opener(), path)
}

fn hand_to(opener: &str, path: &Path) -> Result<(), String> {
    let started = Command::new(opener).arg(path).spawn();
    let mut opener = started.map_err(|error| format!("{opener} did not start ({error})"))?;
    // WHY: Explorer ends with an error also when it opened the folder
    let refused = !cfg!(windows) && has_failed(&mut opener);
    if refused { Err("no app is set to open it".to_owned()) } else { Ok(()) }
}

/// Whether the opener ends with an error soon; one that goes on shows what
/// it was given.
fn has_failed(opener: &mut Child) -> bool {
    let mut ended = (0..ASKED).filter_map(|_| {
        thread::sleep(APART);
        opener.try_wait().ok().flatten()
    });
    ended.next().is_some_and(|ended| !ended.success())
}

/// The day it is.
pub(super) fn today() -> time::Date {
    time::OffsetDateTime::now_utc().date()
}

/// The user's own pictures folder, if there is one and it is not empty.
pub(super) fn pictures() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let named = std::env::var_os("XDG_PICTURES_DIR").map(PathBuf::from);
    let usual = Path::new(&home).join("Pictures");
    let holds_some =
        |folder: &PathBuf| std::fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some());
    named.into_iter().chain([usual]).find(holds_some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opener_matches_the_platform_and_today_is_a_real_day() {
        let expected = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        assert_eq!(opener(), expected);
        assert!((2025..3000).contains(&today().year()));
    }

    /// WHY: Explorer opens a window even for a file that is gone.
    #[cfg(unix)]
    #[test]
    fn a_file_that_is_gone_is_said_not_to_open() {
        let (post, inbox) = crate::shell::tests::post();
        open_path(Path::new("/no/such/photo.jpg"), &post);
        let told = inbox.try_iter().find_map(|msg| match msg {
            crate::app::Msg::Tasks(tasks::Msg::Say(said)) => Some(said),
            _ => None,
        });
        assert!(told.is_some_and(|said| said.starts_with("Could not open /no/such/photo.jpg: ")));
    }

    #[test]
    fn what_does_not_open_is_told() {
        let photo = Path::new("/photos/a.jpg");
        let gone = hand_to("no-such-opener", photo);
        assert!(gone.is_err_and(|why| why.contains("no-such-opener did not start")));
        if cfg!(unix) {
            assert_eq!(hand_to("true", photo), Ok(()));
            assert_eq!(hand_to("false", photo), Err("no app is set to open it".to_owned()));
        }
    }
}
