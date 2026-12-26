//! Reading how a file was made, to make it again, and what music is.

use std::path::{Path, PathBuf};

use sin_core::ContentHash;
use sin_library::{Told, told};
use sin_video::slideshow::parts;

use super::super::Post;
use crate::app::library::remake::{Asking, Found, Msg};

/// Tells how the file asked about was made.
pub(super) fn read(Asking { file, music }: Asking, post: &Post) {
    if let Some(file) = file {
        read_one(file, music, post);
    }
}

/// Tells how the file was made, and whether the music is what it was made
/// with.
pub(super) fn read_one(file: PathBuf, music: Option<PathBuf>, post: &Post) {
    let told = told(&file).map_err(|error| format!("{}: {error}", file.display()));
    let heard = told.as_ref().ok().and_then(Option::as_ref).and_then(heard);
    let music = heard.and_then(|heard| music.filter(|music| hash_of(music) == Some(heard)));
    post.send(Msg::Read(Box::new(Found { file, told, music })));
}

/// What the music was, if the file was made with any.
fn heard(told: &Told) -> Option<ContentHash> {
    parts(&told.making).1.map(|music| music.content)
}

/// Tells what the music is by its bytes.
pub(super) fn hear(music: PathBuf, post: &Post) {
    if let Some(content) = hash_of(&music) {
        post.send(Msg::Heard(music, content));
    }
}

fn hash_of(file: &Path) -> Option<ContentHash> {
    std::fs::read(file).ok().map(|bytes| sin_engine::hash_of(&bytes))
}
