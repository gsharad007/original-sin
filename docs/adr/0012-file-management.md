# 0012: Photos are moved, renamed and binned only when asked, and never lost

Status: accepted

## Context

Picasa, FastStone and every photo manager after them let you tidy the
library from inside it: drag photos to another folder, rename a batch to
`Trip-001`, delete the blurred ones. Until now this app never touched a
user file after import, which kept it safe but sent people back to the file
manager, where sidecars get left behind and albums point at nothing.

The rule that originals always win still holds: a move or rename must never
replace another file, a mistake must be recoverable, and nothing happens
without the user saying so.

## Decision

- Three operations, on the chosen photos (or the one in the viewer):
  **move to folder** (Picasa's "Move to folder"), **rename** (one photo by
  name, many by a pattern) and **move to trash**. There is no copy: export
  already makes copies.
- **Every one asks first.** Move and trash show a dialog that names the
  photo or the count and says what happens; rename shows the pattern, the
  first new names and anything wrong with them, and its button is the
  yes. Enter says yes, Esc or a click outside says no.
- Rename patterns use the export tokens: `{name}`, `{date}`, `{time}`,
  `{seq}`, `{camera}`, `{rating}`. The extension stays. `{seq}` numbers the
  photos in the order they are shown. The dialog refuses a pattern that
  gives two photos one name, takes a name another photo has, or changes
  nothing.
- A move is **create-new**. Every destination, the photo's and its
  sidecars', is checked before anything moves. The photo is hard-linked to
  its new place, which fails if anything is there, and the old name then
  removed; only where the file system has no links (FAT and exFAT memory
  cards) is it renamed, straight after a fresh check. Folders are created
  as needed. Destinations must be inside the library and outside its
  `.original-sin` folder.
- **Sidecars go with their photo**: `IMG_1.JPG.xmp`, and the
  Lightroom-style `IMG_1.xmp` too. When a raw and a JPEG share a stem-style
  sidecar, moving one leaves the sidecar with the other and the moved photo
  gets a copy. If a sidecar cannot follow, the photo is put back.
- **The trash is the operating system's** (the `trash` crate, MIT): the
  Recycle Bin on Windows and the XDG trash on Linux, so every file can be
  restored with the usual tools. The photo's own sidecars go with it; a
  stem-style sidecar shared with another photo stays. Nothing is deleted
  outright anywhere in the app.
- The catalog changes **at once**, before the files move, so edits made
  meanwhile are written to the new places. File jobs run on the same
  writer thread as sidecar writes, so a sidecar write queued before a move
  lands before it, and one queued after lands after. Albums follow moved
  photos and drop binned ones. When the job reports back, anything that
  failed on disk is undone in the catalog and named in the status bar.
- Binning shifts every photo's position, so the undo history starts afresh
  after it. Moves and renames are not undone with Ctrl+Z; the dialog is the
  safeguard, and a second move or rename puts things back.

## Consequences

- People can tidy a library without leaving the app or losing sidecars,
  albums or face names, which live in the sidecars.
- A photo binned by mistake comes back from the system trash. The app does
  not notice a file restored there until the library is next opened.
- The thumbnail and face caches are keyed by content, so a moved or
  renamed photo keeps both without work.
- Another program writing a file at the destination between the check and
  the link loses nothing: the link fails and the move is reported as
  failed. On link-less file systems that window is not closed, only kept
  short.
- Renaming photos into each other's names in one step (swapping two names)
  is refused; it takes two renames.
- Moving between libraries, or to a folder outside the library, is not
  offered.
