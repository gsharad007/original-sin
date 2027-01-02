//! Playing a video in the viewer.
//!
//! A thread asks ffprobe what the video is, then hands on its pictures as
//! ffmpeg decodes them. Each frame of the window takes the pictures whose
//! time has come and draws the newest. Time is kept by the speaker: the
//! sound it has played says how far in the video is, so pictures wait for
//! sound that is late. Without sound, or once it ends or the speaker is
//! gone, the system clock keeps time instead.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use sin_video::play::{self, Clip, Frame, Pictures};

use super::speaker::Speaker;
use crate::gallery::{Gallery, Showing};
use sin_cast::{NearestFrom, SaturatingFrom};

/// The most room a video's pictures are decoded at; a screen rarely shows
/// more, and less is quicker to decode and draw.
const ROOM: (u32, u32) = (1920, 1920);
/// Pictures decoded ahead of the one on screen.
const AHEAD: usize = 4;

enum Decoded {
    Clip(Result<Clip, String>),
    Frame(Frame),
}

/// Time as the system clock keeps it, stopped while paused.
#[derive(Clone, Copy)]
struct Clock {
    base: f64,
    since: Option<Instant>,
}

impl Clock {
    const fn at(base: f64) -> Self {
        Self { base, since: None }
    }

    fn now(&self) -> f64 {
        self.base + self.since.map_or(0.0, |since| since.elapsed().as_secs_f64())
    }

    fn run(&mut self, running: bool) {
        match (running, self.since) {
            (true, None) => self.since = Some(crate::shell::clock::instant()),
            (false, Some(_)) => *self = Self::at(self.now()),
            _ => {}
        }
    }
}

struct Playback {
    path: PathBuf,
    from: f64,
    decoded: Receiver<Decoded>,
    clip: Option<Clip>,
    problem: Option<String>,
    /// The next picture, not yet due.
    waiting: Option<Frame>,
    /// The user wants it playing, not paused.
    wanted: bool,
    /// A picture has been shown, so time can run.
    begun: bool,
    /// ffmpeg has no more pictures.
    finished: bool,
    clock: Clock,
    /// The speaker's playing number while it keeps time.
    sound: Option<u64>,
    shown: f64,
    texture: Option<TextureHandle>,
}

/// What the video is, then its pictures from `from` on, from a thread
/// that ends, with ffmpeg, once nobody listens.
fn decode(video: PathBuf, from: f64) -> Receiver<Decoded> {
    let (send, decoded) = sync_channel(AHEAD);
    thread::spawn(move || {
        let clip = play::probe(&video);
        let started = clip
            .as_ref()
            .map_err(String::clone)
            .and_then(|clip| Pictures::start(&video, clip, from, play::fitted(clip, ROOM)));
        if send.send(Decoded::Clip(clip)).is_err() {
            return;
        }
        let Ok(pictures) = started else { return };
        for frame in pictures {
            if send.send(Decoded::Frame(frame)).is_err() {
                return;
            }
        }
    });
    decoded
}

impl Playback {
    fn start(path: PathBuf, from: f64, wanted: bool) -> Self {
        Self {
            decoded: decode(path.clone(), from),
            path,
            from,
            clip: None,
            problem: None,
            waiting: None,
            wanted,
            begun: false,
            finished: false,
            clock: Clock::at(from),
            sound: None,
            shown: from,
            texture: None,
        }
    }

    /// How far in the video is: by the sound while it plays, else by the
    /// clock, which takes over where the sound ended or the speaker went.
    fn position(&mut self, speaker: Option<&Speaker>) -> f64 {
        let (Some(generation), Some(speaker)) = (self.sound, speaker) else {
            return self.clock.now();
        };
        let shared = &speaker.shared;
        let samples = f64::from(speaker.rate) * f64::from(speaker.channels);
        let heard = self.from + f64::nearest_from(shared.played()) / samples;
        if shared.generation() == generation && !shared.drained() && !shared.is_lost() {
            return heard;
        }
        if shared.is_lost() {
            shared.pause(true);
        }
        self.sound = None;
        self.clock = Clock::at(heard);
        self.clock.run(self.wanted && self.begun);
        self.clock.now()
    }

    fn running(&mut self, speaker: Option<&Speaker>) {
        let running = self.wanted && self.begun;
        self.clock.run(running);
        if let (Some(_), Some(speaker)) = (self.sound, speaker) {
            speaker.shared.pause(!running);
        }
    }

    /// Takes in what the thread found and the pictures now due; gives the
    /// newest to draw.
    fn due(&mut self, speaker: Option<&Speaker>) -> Option<Frame> {
        let mut newest = None;
        while let Some(frame) = self.next_frame(speaker) {
            if !self.begun {
                self.begun = true;
                self.running(speaker);
            } else if !self.wanted || frame.at > self.position(speaker) {
                self.waiting = Some(frame);
                break;
            }
            newest = Some(frame);
        }
        newest
    }

    /// The picture waiting, else the next from the thread, taking in what
    /// the video is on the way.
    fn next_frame(&mut self, speaker: Option<&Speaker>) -> Option<Frame> {
        if let Some(frame) = self.waiting.take() {
            return Some(frame);
        }
        loop {
            match self.decoded.try_recv() {
                Ok(Decoded::Frame(frame)) => return Some(frame),
                Ok(Decoded::Clip(clip)) => self.took_clip(clip, speaker),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.finished = true;
                    return None;
                }
            }
        }
    }

    fn took_clip(&mut self, clip: Result<Clip, String>, speaker: Option<&Speaker>) {
        match clip {
            Ok(clip) => {
                if let Some(speaker) = speaker.filter(|_| clip.sound) {
                    let generation = speaker.shared.begin();
                    speaker.feed(self.path.clone(), self.from, generation);
                    self.sound = Some(generation);
                }
                self.clip = Some(clip);
            }
            Err(why) => self.problem = Some(why),
        }
    }

    fn draw(&mut self, frame: &Frame, ctx: &egui::Context) {
        let size = [usize::saturating_from(frame.width), usize::saturating_from(frame.height)];
        let image = ColorImage::from_rgba_unmultiplied(size, &frame.rgba);
        match &mut self.texture {
            Some(texture) => texture.set(image, TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("video", image, TextureOptions::LINEAR)),
        }
        self.shown = frame.at;
    }

    /// What the viewer shows of it now.
    fn showing(&mut self, speaker: Option<&Speaker>, muted: bool) -> Showing {
        let at = if self.wanted && self.begun { self.position(speaker) } else { self.shown };
        let duration = self.clip.as_ref().map_or(0.0, |clip| clip.duration);
        Showing {
            path: self.path.clone(),
            texture: self.texture.clone(),
            at: if duration > 0.0 { at.clamp(0.0, duration) } else { at },
            duration,
            playing: self.wanted,
            muted,
            problem: self.problem.clone(),
        }
    }

    /// Playing stopped at the end of the video.
    const fn at_end(&self) -> bool {
        self.finished && self.waiting.is_none() && self.begun
    }
}

/// The video playing in the viewer, if any, and the speaker.
pub(crate) struct Player {
    playing: Option<Playback>,
    speaker: Option<Speaker>,
    open_speaker: fn() -> Option<Speaker>,
    /// Gives the speaker once it is open, which may take a while, as for one
    /// that sleeps. A video begins once it is.
    opening: Option<Receiver<Option<Speaker>>>,
    tried_speaker: bool,
    /// There was a speaker once, so one is looked for again when it is gone.
    had_speaker: bool,
    muted: bool,
}

impl Player {
    pub(crate) fn new(open_speaker: fn() -> Option<Speaker>) -> Self {
        Self {
            playing: None,
            speaker: None,
            open_speaker,
            opening: None,
            tried_speaker: false,
            had_speaker: false,
            muted: false,
        }
    }

    /// Has the speaker opened the first time a video plays, and again once
    /// the one there was is gone; says whether it will be another one.
    fn open_speaker(&mut self) -> bool {
        let lost = self.speaker.as_ref().is_some_and(|speaker| speaker.shared.is_lost());
        if self.opening.is_some() || self.tried_speaker && !lost {
            return false;
        }
        let ((sender, opening), open) = (channel(), self.open_speaker);
        thread::spawn(move || drop(sender.send(open())));
        self.opening = Some(opening);
        true
    }

    /// Takes the speaker once it is open; false while it is awaited.
    fn has_opened(&mut self) -> bool {
        let opened = match self.opening.as_ref().map(Receiver::try_recv) {
            None => return true,
            Some(Err(TryRecvError::Empty)) => return false,
            Some(opened) => opened.ok().flatten(),
        };
        self.took_speaker(opened);
        true
    }

    fn took_speaker(&mut self, opened: Option<Speaker>) {
        self.opening = None;
        self.speaker = opened.inspect(|speaker| speaker.shared.mute(self.muted));
        self.had_speaker |= self.speaker.is_some();
        self.tried_speaker = self.speaker.is_some() || !self.had_speaker;
    }

    /// Plays `path` from `from` seconds in. The video already paused
    /// there just goes on; one at its end starts again.
    pub(crate) fn play(&mut self, path: PathBuf, from: f64) {
        let another = self.open_speaker();
        let speaker = self.speaker.as_ref();
        let mut from = from;
        if let Some(playing) = self.playing.as_mut().filter(|playing| playing.path == path) {
            if playing.at_end() {
                from = 0.0;
            } else if !another && (playing.shown - from).abs() < 0.05 {
                playing.wanted = true;
                playing.running(speaker);
                return;
            }
        }
        self.restart(path, from, true);
    }

    fn restart(&mut self, path: PathBuf, from: f64, wanted: bool) {
        if let Some(speaker) = &self.speaker {
            speaker.shared.begin();
        }
        self.playing = Some(Playback::start(path, from, wanted));
    }

    pub(crate) fn pause(&mut self) {
        let speaker = self.speaker.as_ref();
        if let Some(playing) = &mut self.playing {
            playing.shown = playing.position(speaker).max(playing.shown);
            playing.wanted = false;
            playing.running(speaker);
        }
    }

    /// Shows the video from `at` seconds in, playing on if it was.
    pub(crate) fn seek(&mut self, path: PathBuf, at: f64) {
        let wanted = self.playing.as_ref().is_some_and(|p| p.path == path && p.wanted);
        self.restart(path, at.max(0.0), wanted);
    }

    pub(crate) fn mute(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(speaker) = &self.speaker {
            speaker.shared.mute(muted);
        }
    }

    /// Stops playing anything but the video at `path`.
    pub(crate) fn keep(&mut self, path: Option<&Path>) {
        if self.playing.as_ref().is_some_and(|playing| Some(playing.path.as_path()) != path) {
            self.playing = None;
            if let Some(speaker) = &self.speaker {
                speaker.shared.begin();
            }
        }
    }

    /// Draws the pictures now due and tells the gallery what shows.
    pub(crate) fn tick(&mut self, ctx: &egui::Context, gallery: &mut Gallery) {
        let has_opened = self.has_opened();
        let (speaker, muted) = (self.speaker.as_ref(), self.muted);
        let Some(playing) = &mut self.playing else {
            gallery.video = None;
            return;
        };
        if let Some(frame) = has_opened.then(|| playing.due(speaker)).flatten() {
            playing.draw(&frame, ctx);
        }
        if playing.at_end() && playing.wanted {
            playing.wanted = false;
            playing.running(speaker);
        }
        let showing = playing.showing(speaker, muted);
        if playing.wanted || !playing.begun {
            let next = playing.waiting.as_ref().map_or(0.01, |frame| frame.at - showing.at);
            ctx.request_repaint_after(Duration::from_secs_f64(next.clamp(0.002, 0.03)));
        }
        gallery.video = Some(showing);
    }
}

#[cfg(test)]
mod tests;
