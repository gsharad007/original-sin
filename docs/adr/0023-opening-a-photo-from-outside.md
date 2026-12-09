# 0023: A photo opened from outside is looked at, not adopted

Status: accepted

## Context

Picasa and FastStone open when you double-click a photo in Explorer or a
file manager. Before this, the app only opened its library folder. Giving
it a file did nothing, and nothing told the desktop that it opens photos.

A photo opened this way may be inside the library or anywhere else: a
download, a card, a USB stick. Making that folder the library would lose
the user's real library setting. Opening it there would also write a
`.original-sin` folder and sidecars into a place the user only meant to
look at.

## Decision

- `original-sin <photo or folder>` opens it. The path is made absolute
  first, so a relative path from a terminal works.
- Dropping a photo or folder on the window does the same, except on the
  Import tab, where a dropped folder is an import source.
- A photo inside the library opens there, in the viewer, with every
  collection shown so it is never hidden by a search.
- A photo anywhere else opens its folder as a visit:
  - The folder is read like a library, and the photo opens in the viewer.
  - The library setting is not changed, so it is not saved for next time.
  - A line at the top says "Looking at <folder>", with a "Back to your
    library" button.
  - Choosing a library folder ends the visit.
- A folder opens the same way, as a visit, or as the library when it is
  the library.
- The desktop is told the app opens photos:
  - On Linux, `packaging/linux/original-sin.desktop` takes a file (`%f`)
    and lists the image types. The window's app id, `original-sin`,
    matches it, so the desktop shows the right icon and name.
  - On Windows, the installer registers the file types (see the installer
    decision). The window icon is built into the program.
- eframe names its settings folder after the window's app id once one is
  set. The settings file is pinned to the folder earlier versions used,
  named after the app, so the library setting carries over.
- The icon is a purple rounded square with a white apple, in
  `packaging/icon` as SVG, a 256-pixel PNG and a Windows `.ico`.

## Consequences

- A visit reads the folder the same way a library is read. Edits,
  ratings and tags made during a visit are written beside the photos in
  that folder, as the originals-win rule allows: the photos themselves
  are never changed. A visit to a read-only folder can look but not save.
- Only the first argument is used. Opening many files at once from a file
  manager opens the first one's folder, which shows the others too when
  they are in the same folder.
- A second double-click starts a second window. There is no single
  running instance that takes later files.
- The window icon and app id were checked on Linux under X. Whether a
  desktop shows the icon depends on the `.desktop` file being installed,
  which the Linux package does.
