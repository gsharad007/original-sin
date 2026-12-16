//! Videos: a picture of each, playing them and trimming them.
//!
//! The work is done by the `ffmpeg` and `ffprobe` programs when they are
//! on the PATH or beside the app. They run as separate programs and are
//! never linked in. Without them, videos show a placeholder and still play
//! in the system's own player.

pub mod play;
pub mod slideshow;
pub use slideshow::grow;
pub mod trim;

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use image::{DynamicImage, ImageFormat};
use sin_core::MediaKind;

/// How long one frame may take before ffmpeg is stopped.
const PATIENCE: Duration = Duration::from_secs(20);
/// The most a frame may weigh, so a confused ffmpeg cannot fill memory.
const MOST_BYTES: u64 = 64 << 20;
/// Where the frame is taken, in seconds: a second in misses black fades.
const INTO: &str = "1";

/// Whether the file's extension says it is a video.
pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .and_then(MediaKind::from_extension)
        .is_some_and(|kind| kind == MediaKind::Video)
}

/// The ffmpeg program this machine has, looked for once.
pub fn ffmpeg() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND.get_or_init(|| find(&program_name("ffmpeg"), &search_path())).as_deref()
}

/// The ffprobe program, which comes with ffmpeg, looked for once.
pub fn ffprobe() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND.get_or_init(|| find(&program_name("ffprobe"), &search_path())).as_deref()
}

fn program_name(program: &str) -> String {
    format!("{program}{}", std::env::consts::EXE_SUFFIX)
}

/// The app's own folder, then the PATH.
fn search_path() -> Vec<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside.into_iter().chain(std::env::split_paths(&path)).collect()
}

fn find(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    folders.iter().map(|folder| folder.join(name)).find(|candidate| candidate.is_file())
}

/// A frame of the video fitted inside a square of `side`, turned the way
/// the video plays. Clips shorter than a second give their first frame.
#[must_use]
pub fn frame(path: &Path, side: u32) -> Option<DynamicImage> {
    frame_with(ffmpeg()?, path, side, PATIENCE)
}

fn frame_with(ffmpeg: &Path, path: &Path, side: u32, patience: Duration) -> Option<DynamicImage> {
    grab(ffmpeg, path, side, (INTO, patience)).or_else(|| grab(ffmpeg, path, side, ("0", patience)))
}

fn grab(
    ffmpeg: &Path,
    path: &Path,
    side: u32,
    (at, patience): (&str, Duration),
) -> Option<DynamicImage> {
    let fit =
        format!("scale=w='min(iw,{side})':h='min(ih,{side})':force_original_aspect_ratio=decrease");
    let mut child = quiet(&mut Command::new(ffmpeg))
        .args(["-nostdin", "-v", "error", "-ss", at, "-i"])
        .arg(input(path))
        .args(["-frames:v", "1", "-vf", &fit, "-f", "image2pipe", "-c:v", "png", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(MOST_BYTES).read_to_end(&mut bytes).map(|_| bytes)
    });
    let finished = finished(&mut child, patience);
    let bytes = reader.join().ok()?.ok()?;
    finished.then_some(())?;
    image::load_from_memory_with_format(&bytes, ImageFormat::Png).ok()
}

/// No console window flashing up on Windows, where the app has none.
#[cfg(windows)]
fn quiet(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
const fn quiet(command: &mut Command) -> &mut Command {
    command
}

/// The path as ffmpeg's file protocol, so a name with a colon in it is
/// never read as some other protocol.
fn input(path: &Path) -> OsString {
    let mut input = OsString::from("file:");
    input.push(path.as_os_str());
    input
}

/// Waits for the program, stopping it once `patience` runs out. True when
/// it finished and said it succeeded.
fn finished(child: &mut Child, patience: Duration) -> bool {
    let deadline = crate::clock::instant() + patience;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if crate::clock::instant() < deadline => {
                thread::sleep(Duration::from_millis(20));
            }
            _ => {
                drop(child.kill());
                drop(child.wait());
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_are_known_by_their_extension() {
        assert!(is_video(Path::new("clip.MP4")) && is_video(Path::new("a/b.mov")));
        assert!(!is_video(Path::new("photo.heic")) && !is_video(Path::new("no-extension")));
    }

    #[test]
    fn the_program_is_looked_for_in_each_folder() {
        let folder = tempfile::tempdir().expect("folder");
        let name = program_name("ffmpeg");
        assert!(find(&name, &[folder.path().to_path_buf()]).is_none());
        std::fs::write(folder.path().join(&name), b"").expect("write");
        let found = find(&name, &[PathBuf::from("/nowhere"), folder.path().to_path_buf()]);
        assert_eq!(found, Some(folder.path().join(&name)));
        assert!(!search_path().is_empty(), "at least the app's own folder");
        assert_eq!(input(Path::new("/a:b.mp4")), OsString::from("file:/a:b.mp4"));
    }

    #[test]
    fn a_missing_program_gives_no_frame() {
        let missing = Path::new("/no/such/ffmpeg");
        assert!(frame_with(missing, Path::new("clip.mp4"), 64, PATIENCE).is_none());
    }

    /// The real ffmpeg, when this machine has one: a two-second clip it
    /// makes itself comes back as a fitted frame.
    #[test]
    fn real_ffmpeg_takes_a_fitted_frame() {
        let Some(ffmpeg) = ffmpeg() else { return };
        let folder = tempfile::tempdir().expect("folder");
        let clip = folder.path().join("clip.mp4");
        let made = Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
            .args(["testsrc=duration=2:size=320x240:rate=10", "-pix_fmt", "yuv420p"])
            .arg(&clip)
            .status()
            .is_ok_and(|status| status.success());
        if made {
            let image = frame(&clip, 100).expect("a frame");
            assert_eq!((image.width(), image.height()), (100, 75));
        }
    }

    #[cfg(unix)]
    mod stand_in {
        use std::os::unix::fs::PermissionsExt;

        use super::*;

        /// A shell script in ffmpeg's place that runs `body`.
        fn program(folder: &Path, body: &str) -> PathBuf {
            let script = folder.join("ffmpeg");
            std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).expect("write");
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
                .expect("mode");
            script
        }

        fn png(folder: &Path) -> PathBuf {
            let file = folder.join("frame.png");
            DynamicImage::new_rgb8(40, 30).save(&file).expect("save");
            file
        }

        #[test]
        fn the_frame_is_read_from_what_the_program_prints() {
            let folder = tempfile::tempdir().expect("folder");
            let frame = png(folder.path());
            let said = folder.path().join("args");
            let body = format!("echo \"$@\" > '{}'\ncat '{}'", said.display(), frame.display());
            let ffmpeg = program(folder.path(), &body);
            let image = frame_with(&ffmpeg, Path::new("/v/clip.mp4"), 64, PATIENCE).expect("frame");
            assert_eq!((image.width(), image.height()), (40, 30));
            let args = std::fs::read_to_string(said).expect("args");
            assert!(args.contains("-ss 1 -i file:/v/clip.mp4 -frames:v 1"), "{args}");
        }

        #[test]
        fn short_clips_fall_back_to_the_first_frame() {
            let folder = tempfile::tempdir().expect("folder");
            let frame = png(folder.path());
            let body = format!("[ \"$5\" = 0 ] || exit 1\ncat '{}'", frame.display());
            let ffmpeg = program(folder.path(), &body);
            assert!(frame_with(&ffmpeg, Path::new("short.mp4"), 64, PATIENCE).is_some());
        }

        #[test]
        fn a_stuck_program_is_stopped_and_failures_give_nothing() {
            let folder = tempfile::tempdir().expect("folder");
            let stuck = program(folder.path(), "exec sleep 10");
            let started = crate::clock::instant();
            let patience = Duration::from_millis(200);
            assert!(frame_with(&stuck, Path::new("a.mp4"), 64, patience).is_none());
            assert!(started.elapsed() < Duration::from_secs(5), "stopped, not waited for");
            let junk = program(folder.path(), "echo not a picture");
            assert!(frame_with(&junk, Path::new("a.mp4"), 64, PATIENCE).is_none());
        }
    }
}
