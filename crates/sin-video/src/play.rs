//! Playing a video: what it is, its pictures and its sound.
//!
//! `ffprobe` says how long the video is, its shape and whether it has
//! sound. `ffmpeg` then decodes it from any point, on the graphics card
//! where it can, into raw pictures at a steady rate and into sound
//! samples, through pipes. Both run as separate programs, stopped as soon
//! as they are dropped.

use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use sin_cast::SaturatingFrom;
use sin_imaging::video::{ffmpeg, ffprobe, input, quiet};

/// What a video is, as far as playing it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// In seconds.
    pub duration: f64,
    /// The pictures' shape as they play, already turned.
    pub width: u32,
    /// The pictures' height, as they play.
    pub height: u32,
    /// Pictures a second.
    pub rate: f64,
    /// Whether the video has sound.
    pub sound: bool,
}

/// Pictures a second when the video does not say.
const RATE: f64 = 30.0;
/// The most pictures a second played: more only costs work.
const MOST_RATE: f64 = 60.0;

/// What `ffprobe` says of the video at `path`.
///
/// # Errors
///
/// Fails when `ffprobe` cannot be run or does not describe a video.
pub fn probe(path: &Path) -> Result<Clip, String> {
    let program = &ffprobe().ok_or("Playing videos needs ffprobe, which comes with ffmpeg.")?;
    probe_with(program, path)
}

fn probe_with(program: &Path, path: &Path) -> Result<Clip, String> {
    let entries = "format=duration:stream=codec_type,width,height,avg_frame_rate:\
                    stream_side_data=rotation:stream_tags=rotate";
    let output = quiet(&mut Command::new(program))
        .args(["-v", "error", "-show_entries", entries, "-of", "default=noprint_wrappers=1"])
        .arg(input(path))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run ffprobe: {e}"))?;
    let said = String::from_utf8_lossy(&output.stdout);
    read_probe(&said).ok_or_else(|| {
        let why = String::from_utf8_lossy(&output.stderr);
        let why = why.lines().last().unwrap_or("it is not a video ffmpeg can read");
        format!("Could not play {}: {why}", path.display())
    })
}

/// A stream's `key=value` pairs, its kind first.
type Stream<'a> = Vec<(&'a str, &'a str)>;

/// The streams and the length in ffprobe's `key=value` lines.
fn streams(text: &str) -> Option<(Vec<Stream<'_>>, f64)> {
    let mut streams: Vec<Stream<'_>> = Vec::new();
    let mut duration = None;
    for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
        match key {
            "codec_type" => streams.push(vec![(key, value)]),
            "duration" => duration = value.parse::<f64>().ok().filter(|d| d.is_finite()),
            _ => streams.last_mut()?.push((key, value)),
        }
    }
    Some((streams, duration.filter(|d| *d > 0.0)?))
}

/// The first video stream, whether there is sound, and the length, from
/// ffprobe's `key=value` lines. A quarter turn swaps the shape.
fn read_probe(text: &str) -> Option<Clip> {
    let (streams, duration) = streams(text)?;
    let kind = |stream: &Stream<'_>, wanted| stream.first().is_some_and(|(_, k)| *k == wanted);
    let video = streams.iter().find(|stream| kind(stream, "video"))?;
    let value = |key| video.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let (width, height) = (value("width")?.parse().ok()?, value("height")?.parse().ok()?);
    let turn =
        value("rotation").or_else(|| value("TAG:rotate")).and_then(|r| r.parse::<f64>().ok());
    let quarter = turn.is_some_and(|degrees| (degrees.abs() + 45.0) % 180.0 >= 90.0);
    let (width, height) = if quarter { (height, width) } else { (width, height) };
    Some(Clip {
        duration,
        width,
        height,
        rate: value("avg_frame_rate").and_then(rate).unwrap_or(RATE),
        sound: streams.iter().any(|stream| kind(stream, "audio")),
    })
    .filter(|clip| clip.width > 0 && clip.height > 0)
}

/// `30000/1001` as pictures a second, if it is a sensible rate.
fn rate(text: &str) -> Option<f64> {
    let (top, bottom) = text.split_once('/').unwrap_or((text, "1"));
    let rate = top.parse::<f64>().ok()? / bottom.parse::<f64>().ok()?;
    (rate.is_finite() && rate >= 1.0).then(|| rate.min(MOST_RATE))
}

/// The shape pictures are decoded at: the video's own, shrunk to fit
/// `room`, and even, as decoders like.
#[must_use]
pub fn fitted(clip: &Clip, room: (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(room.0) / f64::from(clip.width))
        .min(f64::from(room.1) / f64::from(clip.height))
        .min(1.0);
    let even = |side: u32| {
        let side = u32::saturating_from((f64::from(side) * scale).round());
        (side & !1).max(2)
    };
    (even(clip.width), even(clip.height))
}

/// One picture and when, in the video, it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Seconds from the start of the video.
    pub at: f64,
    /// The picture's width in pixels.
    pub width: u32,
    /// The picture's height in pixels.
    pub height: u32,
    /// The pixels, row by row, four bytes each: red, green, blue and alpha.
    pub rgba: Vec<u8>,
}

/// A running ffmpeg, stopped when dropped.
struct Running {
    child: Child,
    stdout: ChildStdout,
}

impl Running {
    fn start(command: &mut Command) -> Result<Self, String> {
        let mut child = quiet(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not run ffmpeg: {e}"))?;
        let stdout = child.stdout.take().ok_or("ffmpeg gave no output")?;
        Ok(Self { child, stdout })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn ffmpeg_from(from: f64) -> Result<Command, String> {
    let program = &ffmpeg().ok_or("Playing videos needs ffmpeg.")?;
    let mut command = Command::new(program);
    command.args(["-nostdin", "-v", "error", "-hwaccel", "auto", "-ss", &format!("{from:.3}")]);
    Ok(command)
}

/// The pictures of a video from a point on, at a steady rate.
pub struct Pictures {
    running: Running,
    size: (u32, u32),
    from: f64,
    rate: f64,
    count: u32,
}

impl Pictures {
    /// Pictures from `from` seconds in, at `size` (see [`fitted`]).
    ///
    /// # Errors
    ///
    /// Fails when `ffmpeg` cannot be started.
    pub fn start(path: &Path, clip: &Clip, from: f64, size: (u32, u32)) -> Result<Self, String> {
        let mut command = ffmpeg_from(from)?;
        Self::with(&mut command, path, clip, from, size)
    }

    fn with(
        command: &mut Command,
        path: &Path,
        clip: &Clip,
        from: f64,
        size: (u32, u32),
    ) -> Result<Self, String> {
        let filters = format!("fps={},scale={}:{}", clip.rate, size.0, size.1);
        command.arg("-i").arg(input(path));
        command.args(["-map", "0:v:0", "-vf", &filters, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]);
        Ok(Self { running: Running::start(command)?, size, from, rate: clip.rate, count: 0 })
    }
}

impl Iterator for Pictures {
    type Item = Frame;

    /// The next picture, or none at the end of the video.
    fn next(&mut self) -> Option<Frame> {
        let (width, height) = self.size;
        let mut rgba = vec![0; usize::saturating_from(width) * usize::saturating_from(height) * 4];
        self.running.stdout.read_exact(&mut rgba).ok()?;
        let at = self.from + f64::from(self.count) / self.rate;
        self.count += 1;
        Some(Frame { at, width, height, rgba })
    }
}

/// The sound of a video from a point on, as 32-bit samples, channels
/// interleaved.
pub struct Sound {
    running: Running,
}

impl Sound {
    /// Sound from `from` seconds in, at the speaker's own rate and
    /// channels.
    ///
    /// # Errors
    ///
    /// Fails when `ffmpeg` cannot be started.
    pub fn start(path: &Path, from: f64, rate: u32, channels: u16) -> Result<Self, String> {
        let mut command = ffmpeg_from(from)?;
        Self::with(&mut command, path, rate, channels)
    }

    fn with(command: &mut Command, path: &Path, rate: u32, channels: u16) -> Result<Self, String> {
        command.arg("-i").arg(input(path));
        command.args(["-map", "0:a:0", "-f", "f32le", "-ac", &channels.to_string()]);
        command.args(["-ar", &rate.to_string(), "-"]);
        Ok(Self { running: Running::start(command)? })
    }

    /// Up to `most` more samples, none at the end.
    pub fn read(&mut self, most: usize) -> Vec<f32> {
        let mut bytes = vec![0; most * 4];
        let mut filled = 0;
        while let Some(rest) = bytes.get_mut(filled..).filter(|rest| !rest.is_empty()) {
            match self.running.stdout.read(rest) {
                Ok(0) | Err(_) => break,
                Ok(read) => filled += read,
            }
        }
        let (samples, _) = bytes.get(..filled).unwrap_or_default().as_chunks::<4>();
        samples.iter().map(|sample| f32::from_le_bytes(*sample)).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests;
