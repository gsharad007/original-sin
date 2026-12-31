//! What the library asks the operating system for in its own dialogs,
//! which only a person can answer.

use super::super::dialogs::{pick_folder, pick_made, pick_music, pick_profile, pick_tracks};
use super::super::system::open_path;
use super::super::{Post, detach};
use super::{read_tracks, remaking};
use crate::app::library::remake::Asking;
use crate::app::library::tools::Purpose;
use crate::app::library::{Cmd, colours, tools};

/// Asking the system for a folder, a track or music, or to open a file.
pub(super) fn ask(command: Cmd, post: Post) {
    match command {
        Cmd::PickFolder(purpose) => detach(move || pick(purpose, &post)),
        Cmd::PickGpx => detach(move || pick_track(&post)),
        Cmd::PickMusic => detach(move || pick_song(&post)),
        Cmd::PickMade(asking) => detach(move || pick_file_made(asking, &post)),
        Cmd::FindMusic => detach(move || find_music(&post)),
        Cmd::PickProfile => detach(move || pick_screen_profile(&post)),
        Cmd::OpenPath(path) => detach(move || open_path(&path, &post)),
        // WHY: writes, organising and thumbnails go to the shell's own workers
        _ => {}
    }
}

fn pick_screen_profile(post: &Post) {
    if let Some(file) = pick_profile() {
        post.send(colours::Msg::Choose(colours::Colours::Profile(file)));
    }
}

fn pick(purpose: Purpose, post: &Post) {
    if let Some(folder) = pick_folder() {
        post.send(tools::Msg::Picked(purpose, folder));
    }
}

fn pick_song(post: &Post) {
    if let Some(file) = pick_music() {
        post.send(crate::app::library::slideshow::Msg::Music(Some(file)));
    }
}

fn pick_track(post: &Post) {
    if let Some(files) = pick_tracks() {
        post.send(tools::Msg::Track(read_tracks(&files)));
    }
}

/// Asks for a file, and tells how it was made.
fn pick_file_made(asking: Asking, post: &Post) {
    if let Some(file) = pick_made() {
        remaking::read_one(file, asking.music, post);
    }
}

fn find_music(post: &Post) {
    if let Some(music) = pick_music() {
        remaking::hear(music, post);
    }
}
