use std::sync::Mutex;

use super::*;
use crate::play::{probe, tests::clip};

fn nothing(_: f64) {}

#[test]
fn trimmed_copies_get_names_nothing_has() {
    let folder = tempfile::tempdir().expect("folder");
    let video = folder.path().join("beach.mov");
    assert_eq!(trimmed_name(&video), folder.path().join("beach (trimmed).mov"));
    std::fs::write(folder.path().join("beach (trimmed).mov"), b"x").expect("write");
    assert_eq!(trimmed_name(&video), folder.path().join("beach (trimmed 2).mov"));
    assert_eq!(trimmed_name(Path::new("bare")), PathBuf::from("bare (trimmed)"));
}

#[test]
fn what_was_kept_of_a_video_reads_back() {
    let made = |span| making(Path::new("a.mp4"), ContentHash::from_bytes([1; 32]), span);
    for kept in [((0.1 + 0.2, 7.25), Cut::Exact), ((0.0, 1.0), Cut::Quick)] {
        assert_eq!(from_making(&made(kept)), Some(kept));
    }
    assert_eq!(from_making(&made(((2.0, 1.0), Cut::Quick))), None);
    assert_eq!(from_making(&made(((2.0, 2.0), Cut::Quick))), None, "nothing of it");
    assert_eq!(from_making(&made(((0.0, f64::INFINITY), Cut::Quick))), None);
    assert_eq!(from_making(&Making::new(WHAT, Vec::new())), None);
}

#[test]
fn quick_cuts_start_on_a_key_picture_and_exact_ones_where_asked() {
    let folder = tempfile::tempdir().expect("folder");
    let Some(path) = clip(folder.path(), false) else { return };
    let heard = Mutex::new(Vec::new());
    let report = |done: f64| heard.lock().expect("lock").push(done);
    let quick = folder.path().join("quick.mp4");
    trim(&path, &quick, (0.5, 2.0), Cut::Quick, (&Cancel::default(), &report)).expect("cut");
    let length = probe(&quick).expect("a video").duration;
    assert!((1.9..2.3).contains(&length), "from the key picture at 0: {length}");
    assert!(heard.lock().expect("lock").iter().any(|done| *done > 1.0));
    let exact = folder.path().join("exact.mp4");
    trim(&path, &exact, (0.5, 2.0), Cut::Exact, (&Cancel::default(), &nothing)).expect("cut");
    let length = probe(&exact).expect("a video").duration;
    assert!((1.4..1.7).contains(&length), "{length}");
    let again = trim(&path, &exact, (0.0, 1.0), Cut::Quick, (&Cancel::default(), &nothing));
    assert!(again.is_err_and(|why| why.contains("already there")));
}

#[test]
fn a_stopped_or_failed_trim_leaves_nothing_behind() {
    let folder = tempfile::tempdir().expect("folder");
    let to = folder.path().join("out.mp4");
    let backwards = trim_with(
        Path::new("/no/ffmpeg"),
        Path::new("a.mp4"),
        &to,
        ((2.0, 1.0), Cut::Quick),
        (&Cancel::default(), &nothing),
    );
    assert!(backwards.is_err_and(|why| why.contains("before the start")));
    let missing = trim_with(
        Path::new("/no/ffmpeg"),
        Path::new("a.mp4"),
        &to,
        ((0.0, 1.0), Cut::Quick),
        (&Cancel::default(), &nothing),
    );
    assert!(missing.is_err_and(|why| why.contains("Could not run")));
    assert!(!to.exists());
}

#[cfg(unix)]
mod stand_in {
    use super::*;

    fn program(folder: &Path, body: &str) -> PathBuf {
        sin_fixtures::stand_in(folder, "ffmpeg", body).expect("stand-in")
    }

    fn run(program: &Path, to: &Path, cancel: &Cancel) -> Result<(), String> {
        let span = ((1.0, 2.0), Cut::Exact);
        trim_with(program, Path::new("/v/a.mp4"), to, span, (cancel, &nothing))
    }

    #[test]
    fn what_ffmpeg_says_on_failing_is_passed_on_and_its_output_removed() {
        let folder = tempfile::tempdir().expect("folder");
        let to = folder.path().join("out.mp4");
        let body =
            format!("echo partial > '{}'\necho 'first\nInvalid data' >&2\nexit 1", to.display());
        let failing = program(folder.path(), &body);
        assert_eq!(run(&failing, &to, &Cancel::default()), Err("Invalid data".to_owned()));
        assert!(!to.exists());
        let empty = program(folder.path(), "exit 0");
        assert_eq!(run(&empty, &to, &Cancel::default()), Err("ffmpeg wrote nothing.".to_owned()));
    }

    /// An ffmpeg that notes what it was told, starts writing and never ends.
    fn stuck(folder: &Path, to: &Path) -> PathBuf {
        let said = folder.join("args");
        let body = format!(
            "echo \"$@\" > '{}'\necho partial > '{}'\necho out_time_us=N/A\n\
                echo out_time_us=500000\nexec sleep 10",
            said.display(),
            to.display()
        );
        program(folder, &body)
    }

    #[test]
    fn stopping_ends_ffmpeg_at_once_and_removes_what_it_wrote() {
        let folder = tempfile::tempdir().expect("folder");
        let to = folder.path().join("out.mp4");
        let stuck = stuck(folder.path(), &to);
        let cancel = Cancel::default();
        let started = sin_imaging::clock::instant();
        let stopper = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            stopper.request();
        });
        assert_eq!(run(&stuck, &to, &cancel), Err(STOPPED.to_owned()));
        assert!(started.elapsed() < Duration::from_secs(5) && !to.exists());
        let args = std::fs::read_to_string(folder.path().join("args")).expect("args");
        assert!(args.contains("-ss 1.000 -i file:/v/a.mp4 -t 1.000"), "{args}");
        assert!(args.contains("-crf 18") && args.ends_with(&format!("file:{}\n", to.display())));
    }
}
