//! What a video made of photos says of how it was made.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sin_catalog::{Making, Original};
use sin_output::embed::video;

use super::frames::Card;

/// Which of the photos were shown: those that could be read.
#[derive(Default)]
pub(super) struct Shown(Mutex<BTreeSet<usize>>);

impl Shown {
    /// The photo at `at` as drawn, noted as shown if it was.
    pub(super) fn noted(&self, at: usize, card: Option<Card>) -> Option<Card> {
        if card.is_some()
            && let Ok(mut shown) = self.0.lock()
        {
            shown.insert(at);
        }
        card
    }

    /// Those shown, in the order given.
    pub(super) fn of<'a, T>(&self, photos: &'a [T]) -> Vec<&'a T> {
        let shown = self.0.lock().map(|shown| shown.clone()).unwrap_or_default();
        shown.into_iter().filter_map(|at| photos.get(at)).collect()
    }
}

/// Has the video just made say how it was made, its music last of what it
/// was made from. One that cannot say so is not left behind.
pub(super) fn told(
    video: PathBuf,
    making: Making,
    music: Option<&Path>,
) -> Result<PathBuf, String> {
    match tell(&video, making, music) {
        Ok(()) => Ok(video),
        Err(why) => {
            drop(fs::remove_file(&video));
            Err(why)
        }
    }
}

fn tell(video: &Path, mut making: Making, music: Option<&Path>) -> Result<(), String> {
    if let Some(music) = music {
        let bytes = fs::read(music).map_err(|e| format!("{}: {e}", music.display()))?;
        let heard = Original::whole(music, sin_engine::hash_of(&bytes));
        making.originals.push(heard.with("Use", &"music"));
    }
    match video::tell(video, &making) {
        Ok(true) => Ok(()),
        Ok(false) => Err("The video cannot say how it was made.".to_owned()),
        Err(error) => Err(format!("{}: {error}", video.display())),
    }
}
