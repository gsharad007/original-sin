//! Parts of the photo at its own size, for looking at it closely.
//!
//! One worker of their own draws them all. It holds the photo decoded, and
//! what is worked out once for its edits, so that the first part alone takes
//! more than drawing it does.

use std::ops::ControlFlow;
use std::sync::PoisonError;
use std::time::Duration;

use image::{DynamicImage, RgbaImage};
use sin_imaging::develop::Drawing;
use sin_imaging::picture;

use super::queue::Queue;
use super::{Job, Shared, To, finish};
use crate::gallery::{Key, Look};

/// How long a photo is held at its own size after the last part of it was
/// asked for: it takes much memory.
const HELD: Duration = Duration::from_secs(20);
/// How long to wait for more when none is held: any time will do.
const IDLE: Duration = Duration::from_secs(3600);

/// The part asked for next, if any was in a while; broken off when no one
/// takes the parts any more.
type Next = ControlFlow<(), Option<Job>>;

/// Draws the parts asked for, newest first, until no one takes them.
pub(super) fn work(shared: &Shared, to: To<'_>) {
    let mut next = Next::Continue(None);
    while let Next::Continue(job) = next {
        let job = job.or_else(|| asked(shared, IDLE));
        next = job.map_or(Next::Continue(None), |job| with_photo(shared, job, to));
    }
}

/// The newest part asked for.
fn asked(shared: &Shared, wait: Duration) -> Option<Job> {
    let is_idle = |queue: &mut Queue| queue.parts.is_empty();
    let waited = shared.ready.wait_timeout_while(shared.line(), wait, is_idle);
    waited.unwrap_or_else(PoisonError::into_inner).0.parts.pop()
}

/// Decodes the photo, and draws parts of it until one of another is asked
/// for, or none for a while.
fn with_photo(shared: &Shared, job: Job, to: To<'_>) -> Next {
    let Some(first) = job.key.look().cloned() else { return Next::Continue(None) };
    let kept = (first.content, shared.cache.as_deref());
    let decode = |root| picture::base_or_kept((root, &first.path), kept, u32::MAX);
    let Some(camera) = job.root.as_deref().and_then(decode) else {
        return told(shared, (&job.key, None), to).map_continue(|()| None);
    };
    let is_of_it = |look: &Look| (&look.path, look.content) == (&first.path, first.content);
    let mut next = Some(job);
    while let Some(job) = next.take_if(|job| job.key.look().is_some_and(is_of_it)) {
        next = with_edits(shared, (&camera, job), to)?;
    }
    Next::Continue(next)
}

/// Draws parts of the photo with the edits this first one asks for, until
/// one with others is asked for, or none for a while.
fn with_edits(shared: &Shared, (camera, first): (&DynamicImage, Job), to: To<'_>) -> Next {
    let Key::Part(look, mut part) = first.key else { return Next::Continue(None) };
    let mut drawing = None;
    loop {
        let begun = || Drawing::new(camera, &look.develop, None);
        let mut draw = || drawing.get_or_insert_with(begun).part(part);
        let drawn = if look.develop.is_untouched() { draw() } else { shared.close.noted(draw) };
        let drawn = Some(drawn).filter(|drawn| !drawn.is_empty());
        told(shared, (&Key::Part(look.clone(), part), drawn), to)?;
        part = match asked(shared, HELD) {
            Some(Job { key: Key::Part(next, part), .. }) if next == look => part,
            other => return Next::Continue(other),
        };
    }
}

/// Hands over what came of one part.
fn told(shared: &Shared, made: (&Key, Option<RgbaImage>), to: To<'_>) -> ControlFlow<()> {
    if finish(shared, made, to) { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc::channel;

    use sin_catalog::develop::Develop;
    use sin_core::ContentHash;
    use sin_imaging::develop::Part;

    use super::*;
    use crate::shell::tests::Canned;

    #[test]
    fn parts_are_drawn_one_after_another_until_one_with_other_edits_is_asked_for() {
        let part = |exposure, left| {
            let content = ContentHash::from_bytes([5; 32]);
            let develop = Develop { exposure, ..Develop::default() };
            let look = Look { path: "a.png".into(), content, develop };
            Key::Part(look, Part { corner: (left, 0), size: (9, 9) })
        };
        let shared = Shared::new(None, (Canned::new(Ok(Vec::new())), ""), 0);
        let last_first = vec![part(2, 0), part(1, 9)];
        assert_eq!(shared.line().ask(last_first, Some(Path::new("/lib"))).len(), 0);
        let (sender, made) = channel();
        let camera = DynamicImage::new_rgb8(40, 30);
        let first = Job { key: part(1, 0), root: None };
        let to = (&sender, &eframe::egui::Context::default());
        let next = with_edits(&shared, (&camera, first), to).continue_value().flatten();
        assert_eq!(next.map(|job| job.key), Some(part(2, 0)));
        let made: Vec<Key> = made.try_iter().map(|(key, _)| key).collect();
        assert_eq!(made, [part(1, 0), part(1, 9)]);
    }
}
