//! What was read of the files moved, known by where they are now.

use std::io;
use std::path::{Path, PathBuf};

use super::{Job, Outcome};

/// Has what was read of the files moved known by where they are now, so that
/// none is read again for it. A file moved from one folder of the library to
/// another added to it is.
///
/// # Errors
///
/// Fails when that cannot be kept; the files are then read again.
pub fn remember((root, scans): (&Path, &Path), job: &Job, done: &[Outcome]) -> io::Result<()> {
    let Job::Relocate(moves) = job else { return Ok(()) };
    let made = moves.iter().zip(done).filter(|(_, (_, result))| result.is_ok());
    let whole = made.map(|((from, to), _)| (root.join(from), root.join(to)));
    let made: Vec<(PathBuf, PathBuf)> = whole.collect();
    let added = crate::folders::load(root);
    let places = std::iter::once(root).chain(added.iter().map(PathBuf::as_path));
    let mut moves = places.map(|place| (place, within(place, &made)));
    moves.try_for_each(|(place, made)| sin_engine::moved(place, scans, &made))
}

/// The moves within a folder, by paths from it.
fn within(folder: &Path, moves: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, PathBuf)> {
    let inside = |path: &Path| path.strip_prefix(folder).map(Path::to_path_buf).ok();
    moves.iter().filter_map(|(from, to)| inside(from).zip(inside(to))).collect()
}

#[cfg(test)]
mod tests {
    use super::super::carry_out;
    use super::super::tests::library;
    use super::*;

    #[test]
    fn moved_photos_are_not_read_again_wherever_they_are() {
        let (root, other) = (library(&["a.jpg", "b.jpg"]), library(&["c.jpg"]));
        let scans = tempfile::tempdir().expect("scans");
        crate::folders::add(root.path(), other.path()).expect("added");
        let read = |folder: &Path| {
            let memory = sin_engine::Memory { folder: Some(scans.path()), again: false };
            let cancel = sin_engine::Cancel::default();
            sin_engine::index(folder, memory, &cancel, &|_| {}).expect("read").reuse.read
        };
        assert_eq!((read(root.path()), read(other.path())), (2, 1));
        let there = |name: &str| other.path().join(name);
        let moves = [("a.jpg".into(), "2024/z.jpg".into()), (there("c.jpg"), there("d.jpg"))];
        let gone = ("gone.jpg".into(), "b.jpg".into());
        let job = Job::Relocate(moves.into_iter().chain([gone]).collect());
        let done = carry_out(root.path(), &job, &|_| Ok(()));
        remember((root.path(), scans.path()), &job, &done).expect("kept");
        assert_eq!((read(root.path()), read(other.path())), (0, 0));
    }
}
