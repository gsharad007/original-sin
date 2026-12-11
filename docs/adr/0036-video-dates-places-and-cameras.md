# 0036: Videos are dated, placed and named by what they say of themselves

Status: accepted; the clock of videos giving only universal time is
worked out from the photos beside them since ADR 0052

## Context

Until now a video's date came only from a Takeout's JSON (ADR 0010).
Videos copied from a phone or camera had no date at all: they sat under
"No date", out of the timeline, the events and "On this day", and away from
the photos taken beside them. Every other photo manager reads the date,
the place and the phone a video was taken on from the file.

MP4, MOV, M4V and 3GP files, which is what phones and most cameras write,
keep this in their `moov` box. Where in the file that box sits differs:
iPhones and Android phones often put it after the pictures, at the end.

## Decision

- While a video is hashed for the library or a Takeout, its bytes stream
  past a small reader that skips every top-level box but `moov` and keeps
  that one (up to 64 MB, far more than a long video's tables). Nothing is
  read twice, nothing is read when the scan cache already knows the file,
  and videos inside a Takeout's zip parts are read the same way. No
  ffmpeg is needed.
- The time comes from Apple's `com.apple.quicktime.creationdate`, which
  iPhones write with its offset from universal time (`2023-05-14T10:20:30-0700`),
  so both the video's own clock and the universal time are known. Without
  it, the universal time in `mvhd` is used (clocks set before 1971 count
  as unset), and turned into the time this computer's clock showed then,
  with its summer time, because other phones and cameras give no offset.
  The photos taken beside a video carry their camera's clock time, so this
  keeps them together on the timeline.
- The place comes from Apple's `com.apple.quicktime.location.ISO6709`,
  else from `©xyz` in the user data (what Android phones write), else
  from a 3GPP `loci` box (what ffmpeg and some cameras write). ISO 6709
  points are read in degrees, in degrees and minutes, and in degrees,
  minutes and seconds.
- The phone or camera comes from Apple's `com.apple.quicktime.model`, else
  `©mod`.
- The scan cache keeps the universal time too, as version 3. A version 2
  cache keeps its photos, which read the same, and its videos are read
  again once, so a large library is not read again in full.

## Consequences

- Phone and camera videos join the timeline, events, "On this day", the
  map and searches by year, place or camera.
- A video from a phone other than an iPhone is put on this computer's
  clock. One taken abroad shows at home time, off by the difference, as in
  most apps. A photo's date can be corrected for it, as for photos.
- Takeout videos are filed into the library's dated folders by their own
  clock where they give one, as photos are; Google's JSON still gives
  their universal time and place, which the merge uses as before. The
  judge only compares photos' clocks, so nothing it decides changes.
- AVI, MKV, WebM, WMV and AVCHD (`.mts`) videos keep their dates elsewhere
  and still have none of their own.
- The reader is tested on boxes built in the tests (at either end of the
  file, large sizes, a box running to the end, files that are not boxes),
  on a clip the real ffmpeg made with a date and place, end to end through
  the scan and its cache, and by the loose-files fuzz target, which now
  also writes its input as a video.
