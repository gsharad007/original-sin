//! The computer's speaker, fed with a video's sound.
//!
//! One output stream is opened the first time a video plays and kept. The
//! sound comes in through a queue a reader thread fills; the stream's own
//! thread empties it and counts what it played, which is the clock the
//! pictures follow. Anything but 32- or 16-bit sound, or no speaker, and
//! videos play silent, as does a video whose speaker is unplugged.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use sin_cast::SaturatingFrom;
use sin_video::play::Sound;

/// Problems a device gets over.
const PASSING: [ErrorKind; 4] =
    [ErrorKind::DeviceBusy, ErrorKind::DeviceChanged, ErrorKind::RealtimeDenied, ErrorKind::Xrun];

/// What the reader and the speaker share.
#[derive(Default)]
pub(crate) struct Shared {
    queue: Mutex<VecDeque<f32>>,
    /// Which playing the queue holds; a reader of another one stops.
    generation: AtomicU64,
    /// Samples played since the playing began.
    played: AtomicU64,
    paused: AtomicBool,
    muted: AtomicBool,
    /// The reader came to the end of the sound.
    ended: AtomicBool,
    /// The device is gone, so nothing more is played.
    lost: AtomicBool,
}

impl Shared {
    /// Empties the queue for a new playing, paused, and gives its number.
    pub(crate) fn begin(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.lock().clear();
        self.played.store(0, Ordering::SeqCst);
        self.ended.store(false, Ordering::SeqCst);
        self.paused.store(true, Ordering::SeqCst);
        generation
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<f32>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn pause(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub(crate) fn mute(&self, muted: bool) {
        self.muted.store(muted, Ordering::SeqCst);
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub(crate) fn played(&self) -> u64 {
        self.played.load(Ordering::SeqCst)
    }

    pub(crate) fn queued(&self) -> usize {
        self.lock().len()
    }

    /// Notes what went wrong with the device; most of it means that the
    /// device is gone.
    fn note(&self, problem: ErrorKind) {
        if !PASSING.contains(&problem) {
            self.lost.store(true, Ordering::SeqCst);
        }
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    /// The sound has all been read and played.
    pub(crate) fn drained(&self) -> bool {
        self.ended.load(Ordering::SeqCst) && self.queued() == 0
    }

    /// Fills the speaker's buffer from the queue, silence where it runs
    /// short or while paused, counting only what was played.
    pub(crate) fn fill<T: SizedSample + FromSample<f32>>(&self, out: &mut [T]) {
        let silence = T::from_sample(0.0);
        if self.paused.load(Ordering::SeqCst) {
            out.fill(silence);
            return;
        }
        let gain = if self.muted.load(Ordering::SeqCst) { 0.0 } else { 1.0 };
        let mut queue = self.lock();
        let taken = out.len().min(queue.len());
        for (slot, sample) in out.iter_mut().zip(queue.drain(..taken)) {
            *slot = T::from_sample(sample * gain);
        }
        drop(queue);
        out.iter_mut().skip(taken).for_each(|slot| *slot = silence);
        self.played.fetch_add(u64::saturating_from(taken), Ordering::SeqCst);
    }

    /// Reads the sound into the queue, keeping about `ahead` samples
    /// queued, until the end or until another playing begins.
    pub(crate) fn feed(&self, mut sound: Sound, generation: u64, ahead: usize) {
        let mine = || self.generation.load(Ordering::SeqCst) == generation;
        loop {
            let samples = sound.read(4096);
            if samples.is_empty() {
                break;
            }
            while mine() && self.queued() > ahead {
                thread::sleep(Duration::from_millis(10));
            }
            let mut queue = self.lock();
            if !mine() {
                return;
            }
            queue.extend(samples);
        }
        if mine() {
            self.ended.store(true, Ordering::SeqCst);
        }
    }
}

/// An open output stream and how it wants its sound.
pub(crate) struct Speaker {
    /// None only for a test's speaker with no device behind it.
    _stream: Option<cpal::Stream>,
    pub(crate) rate: u32,
    pub(crate) channels: u16,
    pub(crate) shared: Arc<Shared>,
}

impl Speaker {
    /// The default speaker, if there is one that takes a format the app
    /// can give it.
    pub(crate) fn open() -> Option<Self> {
        let device = cpal::default_host().default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let config = supported.config();
        let shared = Arc::new(Shared::default());
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, &config, Arc::clone(&shared)),
            SampleFormat::I16 => stream::<i16>(&device, &config, Arc::clone(&shared)),
            _ => None,
        }?;
        stream.play().ok()?;
        let (rate, channels) = (config.sample_rate, config.channels);
        Some(Self { _stream: Some(stream), rate, channels, shared })
    }

    /// A speaker with no device behind it: a test plays its sound by
    /// filling from the queue as a device would.
    #[cfg(test)]
    pub(crate) fn silent(rate: u32, channels: u16) -> Self {
        Self { _stream: None, rate, channels, shared: Arc::new(Shared::default()) }
    }

    /// Unplugs a test's speaker.
    #[cfg(test)]
    pub(crate) fn unplug(&self) {
        self.shared.note(ErrorKind::DeviceNotAvailable);
    }

    /// Starts reading the video's sound from `from` seconds in, for the
    /// playing numbered `generation`.
    pub(crate) fn feed(&self, path: PathBuf, from: f64, generation: u64) {
        let (rate, channels, shared) = (self.rate, self.channels, Arc::clone(&self.shared));
        let ahead = usize::saturating_from(rate) * usize::from(channels) / 2;
        drop(thread::spawn(move || match Sound::start(&path, from, rate, channels) {
            Ok(sound) => shared.feed(sound, generation, ahead),
            Err(_) => shared.ended.store(true, Ordering::SeqCst),
        }));
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Option<cpal::Stream> {
    let failing = Arc::clone(&shared);
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| shared.fill(out);
    let fail = move |problem: cpal::Error| failing.note(problem.kind());
    device.build_output_stream::<T, _, _>(*config, fill, fail, None).ok()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_speaker_plays_what_is_queued_and_counts_it() {
        let shared = Shared::default();
        let generation = shared.begin();
        assert_eq!(generation, 1);
        shared.lock().extend([0.5, -0.5, 0.25]);
        let mut out = [1.0f32; 4];
        shared.fill(&mut out);
        assert_eq!((out, shared.played()), ([0.0; 4], 0), "paused: silence, nothing played");
        shared.pause(false);
        shared.fill(&mut out);
        assert_eq!((out, shared.played()), ([0.5, -0.5, 0.25, 0.0], 3));
    }

    #[test]
    fn a_muted_speaker_still_counts_and_drains_at_the_end() {
        let shared = Shared::default();
        shared.begin();
        shared.pause(false);
        let mut out = [1.0f32; 4];
        shared.lock().extend([0.5, -0.5, 0.25, 0.5, 0.5]);
        shared.fill(&mut [0.0f32; 3]);
        shared.mute(true);
        let mut short = [7i16; 1];
        shared.fill(&mut short);
        assert_eq!((short, shared.played(), shared.queued()), ([0], 4, 1), "muted still counts");
        assert!(!shared.drained());
        shared.ended.store(true, Ordering::SeqCst);
        shared.fill(&mut out);
        assert!(shared.drained());
        assert_eq!(shared.begin(), 2);
        assert_eq!((shared.played(), shared.queued(), shared.drained()), (0, 0, false));
    }

    #[test]
    fn only_a_device_that_is_gone_counts_as_lost() {
        let shared = Shared::default();
        shared.note(ErrorKind::Xrun);
        shared.note(ErrorKind::DeviceChanged);
        assert!(!shared.is_lost(), "a crackle or another route plays on");
        shared.note(ErrorKind::DeviceNotAvailable);
        assert!(shared.is_lost());
    }

    /// A two-second tone made by the real ffmpeg, when this machine has one.
    fn tone(folder: &Path) -> Option<PathBuf> {
        let program = sin_imaging::video::ffmpeg()?;
        let clip = folder.join("tone.mp4");
        std::process::Command::new(program)
            .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", "sine=duration=2"])
            .arg(&clip)
            .status()
            .is_ok_and(|status| status.success())
            .then_some(clip)
    }

    /// The real ffmpeg, when this machine has one, feeds a clip's sound
    /// until the queue holds enough, and stops for a newer playing.
    #[test]
    fn the_reader_keeps_the_queue_full_and_gives_way() {
        let folder = tempfile::tempdir().expect("folder");
        let Some(clip) = tone(folder.path()) else { return };
        let shared = Arc::new(Shared::default());
        let generation = shared.begin();
        let sound = Sound::start(&clip, 0.0, 8000, 1).expect("started");
        let feeding = Arc::clone(&shared);
        let reader = thread::spawn(move || feeding.feed(sound, generation, 8000));
        while shared.queued() < 8000 {
            thread::sleep(Duration::from_millis(5));
        }
        shared.begin();
        reader.join().expect("the reader stops");
        assert!(!shared.drained());
        let sound = Sound::start(&clip, 1.5, 8000, 1).expect("started");
        let generation = shared.begin();
        shared.feed(sound, generation, 8000);
        assert!(shared.ended.load(Ordering::SeqCst) && (3000..5000).contains(&shared.queued()));
    }
}
