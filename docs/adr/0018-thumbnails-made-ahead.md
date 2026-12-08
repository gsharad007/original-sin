# 0018: Thumbnails are made ahead, in spare time

Status: accepted

## Context

Thumbnails were made as they came on screen and then kept in a cache on
disk, keyed by the photo's content. Scrolling a fresh library, or a part of
one not seen before, meant a grid of empty frames filling in as each photo
was read and shrunk. Picasa and FastStone make thumbnails in the
background as soon as a folder is known, and Lightroom builds previews
after an import.

This app already had what it needs: the disk cache, worker threads that
load pictures newest request first, and a quick way to make one thumbnail
(19 ms from a 12-megapixel JPEG, see 0017).

## Decision

- Whenever a library opens or reopens, after an import too, the app asks
  for the thumbnails of every photo: those in the order shown first, then
  the rest. Moved, renamed and copied photos keep their contents, so their
  thumbnails stay good; a new collage is put on screen and made there.
- The shell checks which of them the cache lacks before starting, so a
  library whose thumbnails are all made does nothing more and shows
  nothing.
- The same workers that load pictures make them, but only when nothing on
  screen is waiting, and no more than half of the workers at once (one to
  three). Pictures asked for on screen and in the viewer always go first.
- A newer list replaces an older one; one already being made is finished
  and not counted.
- Thumbnails made ahead go only to the disk cache, not to the graphics
  card, so memory does not grow with the library.
- The status line shows "Making thumbnails 37%" while it runs. The window
  is woken only when the whole percent changes, so it redraws at most a
  hundred times, not once a photo.
- There is no setting. Nothing is made when there is no cache folder.

## Consequences

Measured in a release build on four cores, under a virtual display with
software rendering, with the 20,000 small JPEGs of 0017 and an empty
cache:

| | |
| --- | --- |
| First thumbnail on screen after launch | 0.41 s, in each of six launches |
| Thumbnails made ahead | 600 to 670 a second on two workers, about two cores' worth |
| All 20,000 | 33 to 40 s, also with the system's file cache dropped first |
| Memory while making them | 164 to 178 MB in all, as much as before |
| A screen of 48 new thumbnails asked for meanwhile | about 60 ms, the same as with nothing made ahead |
| Disk | 334 MB for 20,000, about 17 KB each |

- A library of camera photos takes longer: at 19 ms each, about 100 a
  second on two workers, so 20,000 would take three to four minutes. That
  was worked out, not timed; nor were videos, HEIC or raw photos.
- The CPU is busy for that while, on half the workers, at the system's
  usual priority. On two cores, one is used.
- The cache keeps about 17 KB a photo: 1.7 GB for 100,000 photos. It was
  never trimmed; 0019 gives it a limit.
- Edited thumbnails are drawn from the plain one in the cache, so they
  come quicker too, except cropped ones, which still read the whole photo.
- One launch, straight after a long release build, waited about 35 s with
  the CPU idle before showing the library, then made thumbnails at half the
  usual rate. It did not happen again in nine later launches, including
  from a freshly started display and an emptied file cache, so it is put
  down to the disk still writing out the build.
