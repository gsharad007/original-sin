//! Slideshow videos: chosen photos shown one after another for a few
//! seconds each, fading into each other and slowly zooming, with music if
//! wanted, saved as an MP4 in the library's Slideshows folder.
//!
//! The frames are drawn here, each photo with its edits and turn, and
//! handed to ffmpeg as they are drawn, which encodes them: only the photos
//! on screen are held. Music is added in a second, quick pass once the
//! video's length is known, since photos that cannot be read are left out.

mod frames;
pub mod grow;
mod record;

pub use self::record::parts;

use std::borrow::Cow;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use sin_catalog::Making;
use sin_engine::Cancel;

use self::frames::{Card, Timing, brightness, card, card_size, layers};
use self::record::{Shown, told, without};
use super::trim::{STOPPED, run, wait};
use sin_cast::SaturatingFrom;
use sin_imaging::files::create_free;
use sin_imaging::video::{ffmpeg, input, quiet};
use sin_output::sheet::SheetItem;
use sin_stitch::collage::load;

/// What a slideshow says it is.
pub const WHAT: &str = "slideshow";
/// The folder in the library slideshows are saved in.
pub const FOLDER: &str = "Slideshows";
/// Frames a second.
pub const RATE: u32 = 30;
/// The choices of how long each photo is shown, in seconds.
pub const SECONDS: [u32; 4] = [3, 4, 6, 8];
/// How long the music takes to fade out at the end, in seconds.
const MUSIC_FADE: f64 = 2.0;
/// What a write to ffmpeg that has gone says, before ffmpeg says why.
const GONE: &str = "ffmpeg stopped reading the pictures.";

/// The video's frame size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// The size as a menu shows it.
    pub name: &'static str,
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
}

impl Size {
    /// Every size, in the order a menu shows them.
    pub const ALL: [Self; 4] = [
        Self { name: "1080p", width: 1920, height: 1080 },
        Self { name: "720p", width: 1280, height: 720 },
        Self { name: "Square", width: 1080, height: 1080 },
        Self { name: "Tall", width: 1080, height: 1920 },
    ];

    const fn pixels(self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The size as a video's record gives it, such as `1920x1080`.
    fn written(self) -> String {
        format!("{}x{}", self.width, self.height)
    }

    /// The size a video's record gives, if it is one a menu offers.
    fn of(making: &Making) -> Option<Self> {
        let size = making.text("Size")?;
        Self::ALL.into_iter().find(|known| known.written() == size)
    }
}

/// How a slideshow video is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideshowOptions {
    /// The video's frame size.
    pub size: Size,
    /// How long each photo is shown, in seconds.
    pub seconds: u32,
    /// Each photo fades into the next; otherwise they cut.
    pub fade: bool,
    /// Each photo slowly zooms, in and out in turn.
    pub zoom: bool,
    /// Music to play under the photos, played again if it is short.
    pub music: Option<PathBuf>,
}

impl Default for SlideshowOptions {
    fn default() -> Self {
        Self { size: Size::ALL[0], seconds: 4, fade: true, zoom: true, music: None }
    }
}

impl SlideshowOptions {
    /// How a slideshow of these photos is made, but for its music.
    fn making(&self, photos: &[&SheetItem]) -> Making {
        let originals = photos.iter().map(|item| item.original()).collect();
        Making::new(WHAT, originals)
            .with("Size", &self.size.written())
            .with("Seconds", &self.seconds)
            .with("Fade", &self.fade)
            .with("Zoom", &self.zoom)
    }

    /// What to make of this many photos, each drawn so.
    fn plan<'a>(&'a self, count: usize, draw: Draw<'a>) -> Plan<'a> {
        let (size, timing) = (self.size, Timing::new(self.seconds, self.fade));
        let (name, music) = ("Slideshow.mp4", self.music.as_deref());
        Plan { size, timing, music, name, count, draw }
    }

    /// How a slideshow was made, but for its music, read back from what it
    /// says; none if that is not how this version makes one.
    #[must_use]
    pub fn from_making(making: &Making) -> Option<Self> {
        let seconds = making.value("Seconds").filter(|seconds| (1..=60).contains(seconds))?;
        let (fade, zoom) = (making.value("Fade")?, making.value("Zoom")?);
        Some(Self { size: Size::of(making)?, seconds, fade, zoom, music: None })
    }
}

/// Makes the slideshow of the photos, in order, and gives its path. The
/// video says how it was made.
///
/// It tells how many photos are done as it goes, and one more once the
/// music is added. Stopping it, or failing, leaves nothing behind.
///
/// # Errors
///
/// Fails when the photos cannot be read or `ffmpeg` cannot make the video.
pub fn make(
    root: &Path,
    items: &[SheetItem],
    options: &SlideshowOptions,
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<PathBuf, String> {
    let program = &ffmpeg().ok_or("Making a slideshow needs ffmpeg.")?;
    let made = make_with(program, (root, items), options, (cancel, report));
    made.map_err(
        |why| if why == STOPPED { "Stopped making the slideshow.".to_owned() } else { why },
    )
}

/// What a slideshow is made from: the library and the photos in it.
type Photos<'a> = (&'a Path, &'a [SheetItem]);
/// How to stop, and what to tell of the work done.
type Watch<'a> = (&'a Cancel, &'a (dyn Fn(usize) + Sync));

fn make_with(
    program: &Path,
    (root, items): Photos<'_>,
    options: &SlideshowOptions,
    watch: Watch<'_>,
) -> Result<PathBuf, String> {
    let (width, height) = card_size(options.size.pixels(), options.zoom);
    let shown = Shown::default();
    let draw = |at: usize| {
        let photo = load(root, items.get(at)?, width.max(height));
        let zoom = options.zoom.then_some(at.is_multiple_of(2));
        shown.noted(at, photo.map(|photo| card(&photo, options.size.pixels(), zoom)))
    };
    let plan = options.plan(items.len(), &draw);
    let video = made(program, root, &plan, watch)?;
    let shown = shown.of(items);
    if options.zoom && shown.len() < items.len() {
        // WHY: photos zoom in and out in turn, so one passed over turns round all that follow it
        let shown = without(&video, &shown);
        return make_with(program, (root, &shown), options, watch);
    }
    told(video, options.making(&shown), plan.music)
}

/// How the photo at a place is drawn, if it can be read.
type Draw<'a> = &'a (dyn Fn(usize) -> Option<Card> + Sync);

/// A video to make of photos shown one after another: its frame size,
/// how long each shows, its music, the name it is saved under, how many
/// photos it has, and how each is drawn, if it can be read.
struct Plan<'a> {
    size: Size,
    timing: Timing,
    music: Option<&'a Path>,
    name: &'a str,
    count: usize,
    draw: Draw<'a>,
}

/// Makes the video in the library's Slideshows folder, under a name no
/// file there has, and gives its path. Failing leaves nothing behind.
fn made(program: &Path, root: &Path, plan: &Plan<'_>, watch: Watch<'_>) -> Result<PathBuf, String> {
    if let Some(music) = plan.music {
        heard(program, music)?;
    }
    let folder = root.join(FOLDER);
    let target = fs::create_dir_all(&folder)
        .and_then(|()| create_free(&folder, plan.name, &[]))
        .map_err(|error| format!("{FOLDER}: {error}"))?;
    let made = written(program, &target, plan, watch);
    if made.is_err() {
        drop(fs::remove_file(&target));
    }
    made.map(|()| target)
}

/// Writes the video into `target`, through a file without sound first
/// when music is added.
fn written(
    program: &Path,
    target: &Path,
    plan: &Plan<'_>,
    (cancel, report): Watch<'_>,
) -> Result<(), String> {
    let Some(music) = plan.music else {
        return encode(program, target, plan, (cancel, report)).map(drop);
    };
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = target.parent().unwrap_or_else(|| Path::new(""));
    let silent =
        create_free(folder, &format!(".{name}.partial"), &[]).map_err(|e| e.to_string())?;
    let shown = encode(program, &silent, plan, (cancel, report));
    let made = shown.and_then(|count| {
        let seconds = plan.timing.seconds * whole(count);
        add_music(program, (&silent, target), (music, seconds), cancel)?;
        report(plan.count + 1);
        Ok(())
    });
    drop(fs::remove_file(&silent));
    made
}

/// Draws the slides and has ffmpeg encode them into `to`. Gives how many
/// photos were shown.
fn encode(
    program: &Path,
    to: &Path,
    plan: &Plan<'_>,
    (cancel, report): Watch<'_>,
) -> Result<usize, String> {
    let mut command = encoding(program, plan.size, to);
    let mut child = quiet(&mut command)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not run ffmpeg: {e}"))?;
    let (stdin, stderr) = (child.stdin.take(), child.stderr.take());
    thread::scope(|scope| {
        let said = scope.spawn(|| stderr.map(last_said).unwrap_or_default());
        let (sender, cards) = sync_channel(2);
        scope.spawn(move || deal(plan, cancel, &sender));
        let show = Show { timing: plan.timing, size: plan.size };
        let shown = stdin
            .ok_or_else(|| GONE.to_owned())
            .and_then(|stdin| show.all(cards, stdin, (cancel, report)));
        let status = wait(&mut child, cancel);
        ended(shown, status, &said.join().unwrap_or_default())
    })
}

/// What came of the encoding, from what was drawn, how ffmpeg ended and
/// the last thing it said.
fn ended(
    shown: Result<usize, String>,
    status: Result<ExitStatus, String>,
    said: &str,
) -> Result<usize, String> {
    let status = status?;
    match shown {
        Err(why) if why != GONE => Err(why),
        _ if !status.success() => Err(if said.is_empty() { GONE.to_owned() } else { said.into() }),
        shown => shown,
    }
}

/// ffmpeg's last line on its error stream, read to the end so it never
/// waits for room to write.
fn last_said(mut stream: impl Read) -> String {
    let mut text = String::new();
    drop((&mut stream).take(64 << 10).read_to_string(&mut text));
    drop(io::copy(&mut stream, &mut io::sink()));
    text.lines().last().unwrap_or_default().to_owned()
}

/// The ffmpeg command that encodes frames read from its input into `to`.
fn encoding(program: &Path, size: Size, to: &Path) -> Command {
    let mut command = Command::new(program);
    command.args(["-v", "error", "-nostats", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"]);
    command.args(["-s", &format!("{}x{}", size.width, size.height)]);
    command.args(["-r", &RATE.to_string(), "-i", "pipe:0"]);
    command.args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"]);
    command.args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]);
    command.args(encoder(program)).args(["-movflags", "+faststart", "-f", "mp4"]).arg(input(to));
    command
}

/// H.264 when this ffmpeg has it, which every player plays; otherwise
/// MPEG-4, which ffmpeg always has.
fn encoder(program: &Path) -> &'static [&'static str] {
    if encoders(program).contains(" libx264 ") {
        &["-c:v", "libx264", "-preset", "veryfast", "-crf", "18"]
    } else {
        &["-c:v", "mpeg4", "-q:v", "3"]
    }
}

fn encoders(program: &Path) -> String {
    let listed = quiet(Command::new(program).args(["-hide_banner", "-encoders"]))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    listed.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default()
}

/// Checks that the music has sound ffmpeg can play, before any work.
fn heard(program: &Path, music: &Path) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(["-nostdin", "-v", "error", "-i"]).arg(input(music));
    command.args(["-map", "0:a:0", "-t", "1", "-f", "null", "-"]);
    let played = quiet(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let name = music.file_name().unwrap_or(music.as_os_str()).to_string_lossy();
    if played { Ok(()) } else { Err(format!("{name} has no sound that can be played.")) }
}

/// Copies the pictures of `silent` into `to` with the music under them,
/// played again if short, cut at the video's end and faded out there.
fn add_music(
    program: &Path,
    (silent, to): (&Path, &Path),
    (music, seconds): (&Path, f64),
    cancel: &Cancel,
) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(["-nostdin", "-v", "error", "-nostats", "-y", "-i"]).arg(input(silent));
    command.args(["-stream_loop", "-1", "-i"]).arg(input(music));
    command.args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k"]);
    let fade = (seconds - MUSIC_FADE).max(0.0);
    command.args(["-af", &format!("afade=t=in:d=0.5,afade=t=out:st={fade:.3}:d={MUSIC_FADE}")]);
    command.args(["-t", &format!("{seconds:.3}"), "-movflags", "+faststart", "-f", "mp4"]);
    run(command.arg(input(to)), cancel, &|_: f64| {})
}

/// Draws the cards on another thread, so the next photo is read while
/// this one is shown. Each comes with how many photos are done by then;
/// photos that cannot be read are passed over.
fn deal(plan: &Plan<'_>, cancel: &Cancel, cards: &SyncSender<(Card, usize)>) {
    for at in 0..plan.count {
        if cancel.is_requested() {
            return;
        }
        let Some(card) = (plan.draw)(at) else { continue };
        if cards.send((card, at + 1)).is_err() {
            return;
        }
    }
}

/// How the slides are drawn.
#[derive(Clone, Copy)]
struct Show {
    timing: Timing,
    size: Size,
}

/// A photo's turn on screen, with the photos it fades from and into.
struct Slide<'a> {
    before: Option<&'a Card>,
    this: &'a Card,
    after: Option<&'a Card>,
}

impl Show {
    /// Writes every slide's frames to ffmpeg, in order. Gives how many
    /// photos were shown.
    fn all(
        self,
        cards: Receiver<(Card, usize)>,
        mut out: ChildStdin,
        (cancel, report): Watch<'_>,
    ) -> Result<usize, String> {
        let mut cards = cards.into_iter();
        let (mut this, mut done) = cards.next().ok_or("None of the photos could be read.")?;
        let (mut before, mut count) = (None, 0);
        loop {
            let next = cards.next();
            let after = next.as_ref().map(|(card, _)| card);
            self.slide(&Slide { before: before.as_ref(), this: &this, after }, &mut out, cancel)?;
            report(done);
            count += 1;
            let Some((card, now)) = next else { return Ok(count) };
            before = Some(std::mem::replace(&mut this, card));
            done = now;
        }
    }

    /// Writes one slide's frames.
    fn slide(self, slide: &Slide<'_>, out: &mut impl Write, cancel: &Cancel) -> Result<(), String> {
        let frames = whole_frames(self.timing.seconds);
        for number in 0..frames {
            if cancel.is_requested() {
                return Err(STOPPED.to_owned());
            }
            let at = f64::from(number) / f64::from(RATE);
            out.write_all(&self.frame(slide, at)).map_err(|_| GONE.to_owned())?;
        }
        Ok(())
    }

    /// The frame `at` seconds into the slide.
    fn frame<'a>(self, slide: &Slide<'a>, at: f64) -> Cow<'a, [u8]> {
        let ends = (slide.before.is_some(), slide.after.is_some());
        let shown: Vec<(&Card, f64, f64)> = layers(self.timing, at, ends)
            .into_iter()
            .filter_map(|layer| {
                let card = match layer.offset {
                    -1 => slide.before,
                    1 => slide.after,
                    _ => Some(slide.this),
                };
                Some((card?, layer.progress, layer.weight))
            })
            .collect();
        let light = brightness(self.timing, at, (!ends.0, !ends.1));
        frames::frame(&shown, self.size.pixels(), light)
    }
}

/// Frames in a slide of `seconds`.
fn whole_frames(seconds: f64) -> u32 {
    u32::saturating_from((seconds * f64::from(RATE)).round())
}

fn whole(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests;
