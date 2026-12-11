# 0052: Videos are put on the clock of the photos taken beside them

Status: accepted

## Context

ADR 0036 dated videos by what they say of themselves. iPhones write the
moment with its offset from universal time, so their clock is known.
Android phones and most cameras write only the universal time in `mvhd`,
which was put on this computer's clock. A video taken abroad then showed
at home time: one made at 10:00 in Tokyo, on a laptop in New York, sat
fourteen hours away from the photos taken with it, often on another day
and in another event.

Phones have written the offset of their clock beside a photo's time since
about 2018 (Exif `OffsetTimeOriginal`, `+09:00`), and a Takeout gives
every photo's universal time beside the time its Exif says. Either tells
how far ahead the clock was where the photo was taken.

## Decision

- A photo's universal time is read from `OffsetTimeOriginal`, else
  `OffsetTime`, with its Exif time. An offset past fourteen hours, or not
  written as `+hh:mm`, is ignored.
- Once all the files of a library or Takeout are read, each video that
  gives only universal time is put on the clock of the file taken nearest
  to it, within twelve hours, that knows both its clock and universal
  time: one from the same phone if there is one, else any. Offsets are
  rounded to the quarter hour. With no such file, this computer's clock
  is used as before, with its summer time then.
- The file nearest a video is found by halving: the files whose clock is
  known are sorted by universal time, all together and by camera, and
  only the two either side of the video are looked at, in its camera's
  list and then in all. That is `O(n log n)` for the whole library, and
  nothing is read again. A hundred thousand files, a fifth of them videos
  amid bursts of photos, are settled in 14 ms (a release build on the
  build machine); scanning every photo within twelve hours of each video
  took 86 ms. A property test checks the halving against looking at every
  file.
- A clock worked out this way is marked as guessed. It is never used to
  put another video on a clock, and it is not kept in the scan cache: the
  video's clock is worked out again on every scan, from the photos there
  now. Settling is the same however often it is done.
- The scan cache is version 5. Version 3 and 4 caches keep their videos,
  so videos are not read and hashed again, but forget the clock of each
  one whose clock is exactly this computer's offset then, which is what
  ADR 0036 gave them; their photos are read again for their offsets.

## Consequences

- A video taken abroad sits beside the photos taken there, at the time
  there, in the timeline, events and "On this day".
- A video with no photo within twelve hours that states its clock, from
  an older phone or a camera without one, is still put on this computer's
  clock, as in most apps; its date can be corrected by hand.
- An iPhone video in a version 4 cache, taken where this computer's
  clock is, loses its own clock once and takes that of its neighbours,
  which are nearly always the same.
- A Takeout's videos are put on clocks from the Takeout's photos, and a
  library's from the library's; a video copied from one to the other may
  get its clock from different neighbours.
- Tested on files built in the tests: the nearest photo, the same phone
  first, the twelve-hour edge, guessed and impossible offsets ignored,
  quarter-hour rounding, iPhone videos left alone, a property test that
  every settled clock is within fourteen hours and that settling twice
  changes nothing, Exif offsets read from a JPEG, end to end through the
  index and its cache, and a version 4 cache.
