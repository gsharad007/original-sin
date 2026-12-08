# 0019: The thumbnail cache has a limit

Status: accepted

## Context

Since 0018 every photo's thumbnail is made ahead and kept on disk, about
17 KB each, and nothing was ever removed: thumbnails of photos deleted,
edited in another program or in a library no longer used stayed for good,
and a big library filled the cache without end.

## Decision

- The cache has a limit, 2 GB unless changed: room for about 120,000
  thumbnails. Tools › Thumbnail cache shows what it holds and offers
  512 MB, 1, 2, 5 or 10 GB. The choice is kept with the other settings.
- It is trimmed whenever thumbnails are planned ahead: when a library
  opens, after an import, and when the limit changes.
  - Thumbnails of photos the open library does not have go first, oldest
    first, as far as needed to make room for those it lacks.
  - The library's own go only when the cache is over the limit itself,
    least recently used first, down to nine tenths of the limit, so the
    next few made do not set it off again.
- A thumbnail read from the cache is marked as used, at most once an hour,
  by setting its file's time; trimming goes by that time.
- Only as many thumbnails are made ahead as then fit. Those trimmed are not
  made again ahead, only when they come back on screen.

## Consequences

- Measured in the real app: 20,000 thumbnails (312 MB) were trimmed to a
  200 MB limit in under two seconds of opening the library, leaving
  12,095 (188.7 MB). The library and its scrolling were not held up.
- A library bigger than the limit keeps the thumbnails used most lately;
  the rest are made again as they come on screen, at the speeds in 0017.
- Reading a thumbnail can now write its file's time, once an hour at most.
- Thumbnails of another library, opened before, are the first to go when
  room is short, so switching between two big libraries can make
  thumbnails again.
