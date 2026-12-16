//! Making videos on a worker thread. A trim saves the part kept beside the
//! video under a name nothing has, with the video's own sidecar details; a
//! slideshow, and a video of one person growing up, are saved in the
//! library's Slideshows folder.

use std::path::{Path, PathBuf};

use sin_engine::Cancel;
use sin_library::video::trim::{self, trimmed_name};
use sin_library::video::{grow, slideshow};
use sin_library::{read_meta, sidecar_of, write_meta};

use super::super::Post;
use crate::app::library::growing::{Making, Msg as growing_msg};
use crate::app::library::slideshow::{Msg as slideshow_msg, Showing};
use crate::app::library::video::{Msg, Trimming, tenths};
use crate::app::tasks::{self, Kind};

/// Trims the video, counting tenths of a second as ffmpeg writes them.
pub(super) fn trim(job: &Trimming, cancel: &Cancel, post: &Post) {
    let total = tenths(job.span.1 - job.span.0);
    let report =
        |done: f64| post.send(tasks::Msg::Progress(Kind::Trim, tenths(done).min(total), total));
    post.send(Msg::Trimmed(trimmed(job, cancel, &report)));
}

/// Makes the slideshow, counting the photos shown and then the music.
pub(super) fn slideshow(showing: &Showing, cancel: &Cancel, post: &Post) {
    let total = showing.items.len() + usize::from(showing.options.music.is_some());
    let report = |done| post.send(tasks::Msg::Progress(Kind::Slideshow, done, total));
    let made = slideshow::make(&showing.root, &showing.items, &showing.options, cancel, &report);
    post.send(slideshow_msg::Made(made));
}

/// Makes the growing-up video, counting the frames drawn and then the
/// music.
pub(super) fn grow(making: &Making, cancel: &Cancel, post: &Post) {
    let total =
        grow::steps(making.photos.len(), making.options.pace) + usize::from(making.music.is_some());
    let report = |done| post.send(tasks::Msg::Progress(Kind::Grow, done, total));
    let whose = (making.root.as_path(), making.person.as_str());
    let how = (&making.options, making.music.as_deref());
    let made = grow::make(whose, &making.photos, how, cancel, &report);
    post.send(growing_msg::Made(made));
}

fn trimmed(
    job: &Trimming,
    cancel: &Cancel,
    report: &(dyn Fn(f64) + Sync),
) -> Result<PathBuf, String> {
    let source = job.root.join(&job.path);
    let to = trimmed_name(&source);
    trim::trim(&source, &to, job.span, job.cut, (cancel, report))?;
    keep_details(&job.root, &job.path, &to);
    Ok(to)
}

/// Gives the copy the video's stars, tags, caption and the rest, when it
/// has a sidecar.
fn keep_details(root: &Path, video: &Path, copy: &Path) {
    let Ok(relative) = copy.strip_prefix(root) else { return };
    if sidecar_of(root, video).is_file() {
        let meta = read_meta(root, video);
        drop(write_meta(root, relative, &meta));
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Meta, Rating};
    use sin_library::video::trim::Cut;

    use super::*;
    use crate::app::library::Msg as LibraryMsg;

    /// A two-second clip in `root`, made by the real ffmpeg when this
    /// machine has one.
    fn clip(root: &Path) -> bool {
        let Some(program) = sin_library::video::ffmpeg() else { return false };
        std::process::Command::new(program)
            .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
            .args(["testsrc=duration=2:size=64x48:rate=10", "-pix_fmt", "yuv420p"])
            .arg(root.join("clip.mp4"))
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Keeping the clip's first second.
    fn job(root: &Path) -> Trimming {
        Trimming { root: root.into(), path: "clip.mp4".into(), span: (0.0, 1.0), cut: Cut::Quick }
    }

    /// What trimming on a worker thread tells the app at the end.
    fn trimmed_on_a_worker(job: &Trimming) -> Result<PathBuf, String> {
        let (post, inbox) = crate::shell::tests::post();
        trim(job, &Cancel::default(), &post);
        crate::shell::tests::wait_for(&inbox, |msg| match msg {
            crate::app::Msg::Library(LibraryMsg::Video(Msg::Trimmed(result))) => Some(result),
            _ => None,
        })
    }

    /// The copy is made, and takes the video's details.
    #[test]
    fn the_part_kept_is_saved_beside_the_video_with_its_details() {
        let root = tempfile::tempdir().expect("root");
        if !clip(root.path()) {
            return;
        }
        let meta = Meta { rating: Rating::new(5).expect("5"), ..Meta::default() };
        write_meta(root.path(), Path::new("clip.mp4"), &meta).expect("sidecar");
        let job = job(root.path());
        let copy = trimmed_on_a_worker(&job);
        assert_eq!(copy, Ok(root.path().join("clip (trimmed).mp4")));
        let kept = read_meta(root.path(), Path::new("clip (trimmed).mp4"));
        assert_eq!(kept.rating.stars(), 5);
        let bare = Trimming { span: (0.0, 0.5), ..job };
        std::fs::remove_file(sidecar_of(root.path(), Path::new("clip.mp4"))).expect("removed");
        let second = trimmed(&bare, &Cancel::default(), &|_| {}).expect("trimmed");
        assert!(second.ends_with("clip (trimmed 2).mp4"));
        assert!(!sidecar_of(root.path(), Path::new("clip (trimmed 2).mp4")).exists());
    }
}
