//! Trimming a video: a new file beside it holding the part between two
//! points. The video itself is never changed.
//!
//! A quick cut copies the stored pictures and sound as they are, so
//! nothing is lost and it takes moments, but it can only start on a key
//! picture: the copy starts at the last one before the start asked for.
//! An exact cut decodes and encodes again, with ffmpeg's own choice of
//! encoder for the file's type, at a quality that looks the same.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::Duration;

use sin_catalog::{Making, Original};
use sin_core::ContentHash;
use sin_engine::Cancel;

use sin_imaging::video::{ffmpeg, input, quiet};

/// What a trim stopped by the user says.
pub const STOPPED: &str = "stopped";

/// What a trimmed video says it is.
pub const WHAT: &str = "trimmed video";

/// How a video is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cut {
    /// Lossless and quick, from the key picture at or before the start.
    #[default]
    Quick,
    /// To the picture, encoded again.
    Exact,
}

/// A name for the trimmed copy beside `path` that nothing has yet:
/// `clip (trimmed).mp4`, then `clip (trimmed 2).mp4` and on.
#[must_use]
pub fn trimmed_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|e| format!(".{}", e.to_string_lossy()));
    let extension = extension.unwrap_or_default();
    (1..10_000)
        .map(|n| match n {
            1 => format!("{stem} (trimmed){extension}"),
            n => format!("{stem} (trimmed {n}){extension}"),
        })
        .map(|name| path.with_file_name(name))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| path.with_file_name(format!("{stem} (trimmed){extension}")))
}

/// How the part of the video at `path` between `span`'s seconds is cut out.
#[must_use]
pub fn making(
    path: &Path,
    content: ContentHash,
    ((from, until), cut): ((f64, f64), Cut),
) -> Making {
    let original = Original::whole(path, content).with("From", &from).with("Until", &until);
    let name = CUTS.iter().find(|(_, known)| *known == cut).map_or("", |(name, _)| name);
    Making::new(WHAT, vec![original]).with("Cut", &name)
}

const CUTS: [(&str, Cut); 2] = [("quick", Cut::Quick), ("exact", Cut::Exact)];

/// Which seconds of its video a trimmed one is, and how it was cut, read
/// back from what it says; none if it does not say so.
#[must_use]
pub fn from_making(making: &Making) -> Option<((f64, f64), Cut)> {
    let second = |name| making.originals.first()?.text(name)?.parse().ok();
    let (from, until): (f64, f64) = (second("From")?, second("Until")?);
    let (_, cut) = CUTS.into_iter().find(|(name, _)| Some(*name) == making.text("Cut"))?;
    let sound = from >= 0.0 && from < until && until.is_finite();
    sound.then_some(((from, until), cut))
}

/// Writes the part of `path` from `span.0` to `span.1` seconds to `to`,
/// telling how many seconds of it are done as it goes. Stopping removes
/// what was written.
///
/// # Errors
///
/// Fails when `ffmpeg` cannot be run or ends with an error.
pub fn trim(
    path: &Path,
    to: &Path,
    span: (f64, f64),
    cut: Cut,
    (cancel, report): (&Cancel, &(dyn Fn(f64) + Sync)),
) -> Result<(), String> {
    let program = &ffmpeg().ok_or("Trimming videos needs ffmpeg.")?;
    trim_with(program, path, to, (span, cut), (cancel, report))
}

fn trim_with(
    program: &Path,
    path: &Path,
    to: &Path,
    ((from, until), cut): ((f64, f64), Cut),
    (cancel, report): (&Cancel, &(dyn Fn(f64) + Sync)),
) -> Result<(), String> {
    if until <= from {
        return Err("The end comes before the start.".to_owned());
    }
    if to.exists() {
        return Err(format!("{} is already there.", to.display()));
    }
    let mut command = Command::new(program);
    let result = run(cutting(&mut command, (path, to), (from, until), cut), cancel, report);
    let made = result.and_then(|()| {
        let written = std::fs::metadata(to).is_ok_and(|m| m.len() > 0);
        if written { Ok(()) } else { Err("ffmpeg wrote nothing.".to_owned()) }
    });
    if made.is_err() {
        drop(std::fs::remove_file(to));
    }
    made
}

/// The ffmpeg command that writes the part from `from` to `until`.
fn cutting<'a>(
    command: &'a mut Command,
    (path, to): (&Path, &Path),
    (from, until): (f64, f64),
    cut: Cut,
) -> &'a mut Command {
    command.args(["-nostdin", "-v", "error", "-nostats", "-progress", "pipe:1", "-n"]);
    command.args(["-ss", &format!("{from:.3}"), "-i"]).arg(input(path));
    command.args(["-t", &format!("{:.3}", until - from), "-map", "0:v:0", "-map", "0:a?"]);
    match cut {
        Cut::Quick => command.args(["-c", "copy"]),
        Cut::Exact => command.args(["-crf", "18"]),
    };
    command.args(["-map_metadata", "0", "-avoid_negative_ts", "make_zero"]).arg(input(to))
}

/// Runs ffmpeg to the end, passing on its progress, or stops it.
pub(super) fn run(
    command: &mut Command,
    cancel: &Cancel,
    report: &(dyn Fn(f64) + Sync),
) -> Result<(), String> {
    let mut child = quiet(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not run ffmpeg: {e}"))?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    thread::scope(|scope| {
        scope.spawn(|| stdout.map(|out| progress(out, report)));
        let said = scope.spawn(|| {
            let mut text = String::new();
            stderr.map(|err| err.take(64 << 10).read_to_string(&mut text));
            text
        });
        let status = wait(&mut child, cancel)?;
        let said = said.join().unwrap_or_default();
        let why = said.lines().last().unwrap_or("ffmpeg stopped without saying why").to_owned();
        if status.success() { Ok(()) } else { Err(why) }
    })
}

/// Waits for ffmpeg to finish, or ends it when asked to stop.
pub(super) fn wait(child: &mut Child, cancel: &Cancel) -> Result<ExitStatus, String> {
    loop {
        if cancel.is_requested() {
            drop(child.kill());
            drop(child.wait());
            return Err(STOPPED.to_owned());
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// ffmpeg's `out_time_us=` lines, as seconds done.
fn progress(output: impl Read, report: &(dyn Fn(f64) + Sync)) {
    for line in BufReader::new(output).lines().map_while(Result::ok) {
        let done = line.strip_prefix("out_time_us=").and_then(|us| us.parse::<f64>().ok());
        if let Some(micros) = done.filter(|us| *us >= 0.0) {
            report(micros / 1e6);
        }
    }
}

#[cfg(test)]
mod tests;
