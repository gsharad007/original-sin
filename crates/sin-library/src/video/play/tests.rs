use std::path::PathBuf;

use super::*;

/// A three-second clip with sound, made by the real ffmpeg when this
/// machine has one, a key picture every second; turned, a phone held
/// upright.
pub(crate) fn clip(folder: &Path, turned: bool) -> Option<PathBuf> {
    let program = &ffmpeg()?;
    let clip = folder.join("clip.mp4");
    let mut command = Command::new(program);
    command.args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"]);
    command.args(["testsrc=duration=3:size=320x240:rate=25", "-f", "lavfi", "-i"]);
    command.args(["sine=frequency=440:duration=3", "-pix_fmt", "yuv420p", "-g", "25"]);
    command.args(["-shortest"]).arg(&clip);
    let made = |command: &mut Command| command.status().is_ok_and(|status| status.success());
    made(&mut command).then_some(())?;
    if !turned {
        return Some(clip);
    }
    let upright = folder.join("upright.mp4");
    let mut turning = Command::new(program);
    turning.args(["-nostdin", "-v", "error", "-display_rotation", "90", "-i"]).arg(&clip);
    made(turning.args(["-c", "copy"]).arg(&upright)).then_some(upright)
}

#[test]
fn ffprobe_lines_say_the_shape_rate_length_and_sound() {
    let said = "codec_type=video\nwidth=1920\nheight=1080\navg_frame_rate=30000/1001\n\
                rotation=-90\ncodec_type=audio\navg_frame_rate=0/0\nduration=12.5\n";
    let clip = read_probe(said).expect("a clip");
    assert_eq!((clip.width, clip.height, clip.duration, clip.sound), (1080, 1920, 12.5, true));
    assert!((clip.rate - 29.97).abs() < 0.01);
    let old = "codec_type=video\nwidth=640\nheight=480\navg_frame_rate=0/0\nTAG:rotate=180\n\
                duration=2\n";
    let clip = read_probe(old).expect("a clip");
    assert_eq!((clip.width, clip.height, clip.rate, clip.sound), (640, 480, RATE, false));
    assert_eq!(rate("240/1"), Some(MOST_RATE));
    assert_eq!(read_probe("codec_type=audio\nduration=3\n"), None, "no pictures");
    assert_eq!(read_probe("codec_type=video\nwidth=2\nheight=2\nduration=N/A\n"), None);
    assert_eq!(read_probe("width=2\n"), None, "nothing before the first stream");
}

#[test]
fn pictures_are_shrunk_to_fit_and_kept_even() {
    let clip = Clip { duration: 1.0, width: 1920, height: 1080, rate: 30.0, sound: false };
    assert_eq!(fitted(&clip, (1280, 1280)), (1280, 720));
    assert_eq!(fitted(&clip, (4000, 4000)), (1920, 1080), "never made larger");
    assert_eq!(fitted(&Clip { width: 1001, height: 3, ..clip }, (500, 500)), (500, 2));
}

#[test]
fn the_real_ffprobe_and_ffmpeg_play_a_clip_from_where_asked() {
    let folder = tempfile::tempdir().expect("folder");
    let Some(path) = clip(folder.path(), false) else { return };
    let clip = probe(&path).expect("probed");
    assert_eq!((clip.width, clip.height, clip.rate, clip.sound), (320, 240, 25.0, true));
    assert!((clip.duration - 3.0).abs() < 0.1, "{clip:?}");
    let mut pictures = Pictures::start(&path, &clip, 1.0, (160, 120)).expect("started");
    let first = pictures.next().expect("a picture");
    assert_eq!((first.at, first.width, first.rgba.len()), (1.0, 160, 160 * 120 * 4));
    assert_eq!(pictures.next().map(|frame| frame.at), Some(1.04));
    assert_eq!(pictures.count(), 48);
    let mut sound = Sound::start(&path, 2.0, 48_000, 2).expect("started");
    let heard: usize = std::iter::from_fn(|| Some(sound.read(9600)).filter(|s| !s.is_empty()))
        .map(|samples| samples.len())
        .sum();
    assert!((90_000..=100_000).contains(&heard), "a second of stereo: {heard}");
}

#[test]
fn a_turned_clip_plays_upright() {
    let folder = tempfile::tempdir().expect("folder");
    let Some(path) = clip(folder.path(), true) else { return };
    let clip = probe(&path).expect("probed");
    assert_eq!((clip.width, clip.height), (240, 320));
    let mut pictures = Pictures::start(&path, &clip, 0.0, fitted(&clip, (100, 100))).expect("ok");
    assert_eq!(pictures.next().map(|frame| (frame.width, frame.height)), Some((74, 100)));
}

#[cfg(unix)]
mod stand_in {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn program(folder: &Path, body: &str) -> PathBuf {
        let script = folder.join("ffprobe");
        std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).expect("write");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("mode");
        script
    }

    #[test]
    fn what_ffprobe_prints_is_read_and_its_complaint_passed_on() {
        let folder = tempfile::tempdir().expect("folder");
        let lines = "codec_type=video\nwidth=8\nheight=6\nduration=1.5";
        let speaks = program(folder.path(), &format!("printf '{lines}'"));
        let clip = probe_with(&speaks, Path::new("/v/a.mp4")).expect("a clip");
        assert_eq!((clip.width, clip.height, clip.duration), (8, 6, 1.5));
        let fails = program(folder.path(), "echo 'moov atom not found' >&2; exit 1");
        let why = probe_with(&fails, Path::new("/v/a.mp4")).expect_err("no clip");
        assert!(why.contains("moov atom not found") && why.contains("/v/a.mp4"), "{why}");
        let missing = probe_with(Path::new("/no/ffprobe"), Path::new("a.mp4"));
        assert!(missing.is_err_and(|why| why.contains("Could not run")));
    }

    #[test]
    fn a_program_that_cannot_start_plays_nothing() {
        let clip = Clip { duration: 1.0, width: 4, height: 4, rate: 25.0, sound: true };
        let mut missing = Command::new("/no/ffmpeg");
        assert!(Pictures::with(&mut missing, Path::new("a.mp4"), &clip, 0.0, (4, 4)).is_err());
        assert!(Sound::with(&mut Command::new("/no/ffmpeg"), Path::new("a"), 48_000, 2).is_err());
        let folder = tempfile::tempdir().expect("folder");
        let silent = program(folder.path(), "exit 0");
        let mut pictures =
            Pictures::with(&mut Command::new(&silent), Path::new("a"), &clip, 0.0, (4, 4))
                .expect("started");
        assert_eq!(pictures.next(), None);
        let mut sound = Sound::with(&mut Command::new(&silent), Path::new("a"), 8, 1).expect("ok");
        assert_eq!(sound.read(16), Vec::<f32>::new());
    }
}
