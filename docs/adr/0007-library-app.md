# 0007: The library browser keeps the pure-update shape

Status: accepted

## Context

The app grew from one merge wizard into a photo manager: a library tab with
a thumbnail grid, a viewer and an info panel, a map tab, and an import tab
for phones, cameras, Google Drive and Takeout. Libraries can hold a hundred
thousand photos. ADR 0002 already keeps state pure and effects in the shell.

## Decision

- `app::App` owns the merge wizard's `model::Model` unchanged, plus the
  library, the Drive sign-in, the map and the found devices. `App::step(Msg)
  -> Vec<Cmd>` stays pure; views return messages.
- The catalog is held in memory, indexed once when the library opens, and
  searched and sorted in memory. Only the grid rows on screen are drawn.
- Pictures are not state. Views ask a `Gallery` for textures and record what
  was missing; after each frame the shell hands those wishes to a loader
  thread, newest first, and drops the oldest when the queue is long. The
  gallery keeps a fixed number of thumbnails, full pictures and map tiles,
  oldest out first.
- Sidecar and album writes go to one writer thread so they land in order.
  Everything else (opening, export, contact sheets, look-alikes, place
  names, Drive) runs on its own thread with a cancel flag.
- The import tab feeds any source folder (a camera's `DCIM`, a Drive
  download, a Takeout) to the existing merge wizard. Every import gets the
  same originals-win judging and verified copying.

## Consequences

- Model tests, Gherkin flows and headless view tests cover the browser
  without a display or files.
- Memory grows with the catalog, not with the pictures: a large library costs
  its metadata plus a bounded set of textures.
- Changes made outside the app while it runs are seen after Reload. (ADR
  0027 later picks up photos as they arrive.)
