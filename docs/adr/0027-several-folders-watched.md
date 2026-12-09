# 0027: Several folders in one library, watched for new photos

Status: accepted

## Context

A library was one folder, read when it opened and again on Reload (ADR
0007). People keep photos in more than one place: the Pictures folder, a
second disk, a folder a phone app syncs into. Picasa watched any number of
folders and showed new photos as they arrived. Copying everything into
one folder first is not always possible, and a photo that arrives while
the app is open should not wait for Reload.

## Decision

- Tools › Folders › Add a folder… adds a folder from anywhere on the
  computer to the open library. Its photos are shown with the rest and stay
  where they are. Each added folder can be taken out again; its files are
  left alone. The library's own folder still holds its albums, its saved
  searches and the list of added folders, one full path a line in
  `.original-sin/folders.txt`, so the list goes wherever the library is
  backed up.
- A folder can be added only if it exists and neither holds nor sits in
  the library's own folder or another added folder, compared after
  following links, so no photo is ever in the library twice.
- Photos in the library's own folder are known by their path inside it, as
  before. Photos in an added folder are known by their full path. Every
  place that reads a photo joins its path to the library's folder, and
  joining a full path gives the full path, so reading, thumbnails, sidecars,
  faces, things, descriptions, export and printing need no change. Sidecars
  sit beside their photos in the added folder, as ADR 0006 has it.
- Moving, renaming and binning accept a full path only if it is inside an
  added folder and never steps back up, as they accept a plain path inside
  the library's own folder. "Move to…" takes a folder in an added folder
  too. Anything else is refused as not a place in the library.
- A folder not there, such as a disk not plugged in, stays in the list,
  marked "not there" in the menu. Its photos are not shown until it is back.
  Nothing about them is forgotten: their sidecars are beside them, and the
  cache is keyed by content.
- The backup (ADR 0025) copies each added folder too, under
  `Other folders` by its full path (`D:\Photos` goes to
  `Other folders/D/Photos`), checked and kept the same way. A backup folder
  inside an added folder is refused. An added folder not there is named in
  the report as not backed up, so the backup does not count as complete.
- While a library is open, a thread looks at every one of its folders
  every five seconds, without a file system hook. It reads each folder's
  modification time and lists again only those whose time moved, or that
  changed less than three seconds before they were last listed, since some
  disks keep times to two seconds. Only photos and videos count, by the
  same extensions and the same hidden folders the library reads, so the
  app's own sidecar and album writes are not news.
- When photos came or went, the folders they did so in are compared file
  by file, by size and time, on the next look; once two looks agree, a
  copy in progress has finished. Then the library is read again. That is
  quick, because every file already read is cached by size and time. The
  library stays on screen, and the status line then says how many photos
  arrived or left. If the library is being read already, or files are
  being moved, it is read again once it next finishes.

## Consequences

- A photo copied into any folder of the library shows up five to fifteen
  seconds after its copy ends, with nothing to press.
- Looking costs one file time per folder every five seconds: 3 ms for
  100,000 photos in 2,000 folders on Linux, measured. Taking stock when the
  library opens lists every folder once, 34 ms for the same library.
- A photo changed in place, keeping its name, is not noticed, because its
  folder's time does not move. Reload still reads everything again. On a
  disk whose folders' times do not change, such as some network shares,
  only Reload sees new photos.
- Reading the library again after a change reads every folder's listing,
  not only the one that changed.
- Albums hold full paths for photos in added folders. A library moved to
  another computer shows those photos again only where the same paths are
  there.
- Picasa's `.picasa.ini` files are read from the library's own folder
  only.
