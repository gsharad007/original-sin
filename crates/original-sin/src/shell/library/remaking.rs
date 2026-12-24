//! Reading how a file was made, to make it again, and asking for a file or
//! for the music it was made with.

use std::path::Path;

use sin_core::ContentHash;
use sin_library::{Told, told};
use sin_video::slideshow::parts;

use super::super::Post;
use super::super::system::{pick_made, pick_music};
use crate::app::library::remake::{Asking, Found, Msg};

/// Asks for a file, and tells how it was made.
pub(super) fn pick(asking: Asking, post: &Post) {
    if let Some(file) = pick_made() {
        read(Asking { file: Some(file), ..asking }, post);
    }
}

/// Tells how the file was made, and whether the music is what it was made
/// with.
pub(super) fn read(Asking { file, music }: Asking, post: &Post) {
    let Some(file) = file else { return };
    let told = told(&file).map_err(|error| format!("{}: {error}", file.display()));
    let heard = told.as_ref().ok().and_then(Option::as_ref).and_then(heard);
    let music = music.filter(|music| heard.is_some() && hash_of(music) == heard);
    post.send(Msg::Read(Box::new(Found { file, told, music })));
}

/// What the music was, if the file was made with any.
fn heard(told: &Told) -> Option<ContentHash> {
    parts(&told.making).1.map(|music| music.content)
}

/// Asks for music, and tells what it is by its bytes.
pub(super) fn find_music(post: &Post) {
    let music = pick_music();
    if let Some((music, content)) = music.and_then(|music| hash_of(&music).map(|is| (music, is))) {
        post.send(Msg::Heard(music, content));
    }
}

fn hash_of(file: &Path) -> Option<ContentHash> {
    std::fs::read(file).ok().map(|bytes| sin_engine::hash_of(&bytes))
}
