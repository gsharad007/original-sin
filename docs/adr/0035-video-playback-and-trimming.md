# 0035: Videos play in the viewer and can be trimmed

Status: accepted

## Context

Picasa played videos inside its viewer, and FastStone, digiKam, Lightroom
and Windows Photos do too. Photos and Windows Photos also trim a clip
without leaving the app, which is the edit people make most often to the
videos a phone takes. Until now this app showed one frame of each video
(ADR 0010), and the viewer's Play button handed the file to the system's
own player.

ADR 0010 chose not to link a video decoder into the app: FFmpeg's
libraries are large and licensed apart from the app, they would need C
build tools on every machine that builds it, and each codec's patents
differ from country to country. The same reasons hold for playing and
trimming.

## Decision

- Videos play in the viewer, decoded by the same `ffmpeg` program that
  makes their frames, run as a separate process and never linked in.
  `ffprobe` first reads how long the video is, its shape, how it is
  turned and whether it has sound.
- ffmpeg decodes from any point (`-ss` before the input, so it seeks
  quickly), on the graphics card where it can (`-hwaccel auto`, which falls
  back to the processor). It writes pictures, already turned and fitted
  within 1920 by 1920, as raw RGBA at a steady rate of at most 60 a
  second through a pipe. A second ffmpeg writes the sound as 32-bit float
  samples at the speaker's own rate and channels. Only four pictures are
  decoded ahead, so memory stays small however long the video.
- The sound plays through the system's default output with `cpal`
  (WASAPI on Windows, ALSA on Linux, where PipeWire and PulseAudio both
  serve ALSA programs). The count of samples the speaker has played is the
  clock the pictures follow, so they stay in step with the sound. A video
  without sound, or a machine without a speaker, follows the wall clock.
  Muting keeps the clock running.
- The first picture shows as soon as it is decoded. Pausing stops both
  programs' output at once; playing again restarts them from where the
  video stopped. Seeking while paused shows the picture there. Leaving the
  video, or the viewer, stops both programs.
- Under the video sit play and pause, the time, a mute switch and a bar to
  seek along. Space plays and pauses, M mutes, and I and O mark where the
  part to keep starts and ends. The marks are shaded on the bar.
- "Save the part" writes the marked part as a new video beside the old
  one, named `clip (trimmed).mp4` (then `clip (trimmed 2).mp4` and on).
  The video itself never changes. A quick cut copies the stored pictures
  and sound as they are: nothing is lost and it takes moments, but it can
  only start on a key picture, so it starts at the last one before the
  mark. An exact cut, chosen with "Exact", decodes and encodes again with
  ffmpeg's own encoder for the file's type at a quality that looks the
  same (`-crf 18`). Either way the file's own details are kept
  (`-map_metadata 0`), and the copy takes the video's sidecar: its stars,
  tags, caption, place and people.
- Trimming is a background task like the others: its progress shows in
  the status bar, the stop button stops ffmpeg and removes what it wrote,
  and the library is read again when it is done, so the new video appears.
- When a video cannot play here (no ffmpeg, or a file ffmpeg cannot read),
  the viewer says why and offers to open it in the system's own player, as
  before.

## Consequences

- Playing and trimming need ffmpeg installed, as video frames already did.
  The Debian package recommends it; on Windows it goes on the PATH or
  beside the app. Without it nothing else changes.
- The app now links the system's sound library on Linux (`libasound2`,
  which every desktop has). Building it needs `libasound2-dev`. Windows
  needs nothing new.
- A video plays as smoothly as ffmpeg decodes it. 4K and 8K videos play
  fitted to 1920 pixels, which is what a screen shows in the viewer
  anyway. Pictures and sound reach the app through pipes, which costs a
  copy of each picture; at 1920 by 1080 and 60 a second that is about
  500 MB a second, well within any machine this app supports.
- Seeking restarts ffmpeg, which takes a fraction of a second on most
  videos. Quick cuts start up to a few seconds before the mark on videos
  with key pictures far apart.
- The tests run the real ffmpeg on small clips it makes itself, with and
  without sound and turned a quarter, where ffmpeg is installed: CI's
  Linux jobs install it. Stand-in scripts test what happens when ffmpeg
  fails, stalls or is stopped. The speaker is tested through its queue
  and clock; no test plays sound aloud.
- Videos still have no dates of their own (ADR 0010), and are not edited
  beyond trimming.
