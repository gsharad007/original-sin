# 0020: Background work is shown and stopped in one place

Status: accepted

## Context

Long work had grown up in pieces. The tools (export, contact sheets,
Picasa, look-alikes, place names, faces, what photos show, printing and
collages) shared a single job slot, so a second tool was quietly ignored
while one ran. Sidecar writes had their own unsaved count, thumbnails made
ahead their own percentage, and imports and Drive downloads showed progress
only on their own tabs. One stop token in the shell served all library
work. Reading the library again, after an import or with Reload, put the
whole window back on the opening screen.

## Decision

- Each piece of long work is a task of one kind: reading the library,
  saving changes, making thumbnails, exporting, contact sheets, comparing
  how photos look, place names, Picasa files, faces, what photos show,
  pages, a collage, moving files, comparing with the library before an
  import, importing, and downloading from Google Drive.
- One status line at the bottom of the window shows the oldest task, with
  how far it has got and a Stop button. The others are under a "N more"
  menu, so the line stays one line. Then comes the last thing worth saying,
  with ✖ to dismiss it. The line is hidden when there is nothing to show.
- Different kinds run side by side, and each kind runs once at a time.
  Moving files waits for any work that reads the library's files, and they
  wait for it. A refused start says why, for example "Exporting is already
  under way." or "Moving files has to finish first.", instead of doing
  nothing.
- Every kind can be stopped except saving and moving files, which finish so
  that sidecars and files agree, and naming places, which is one download.
  A stopped task shows "Stopping…" until the work answers. Each kind has its
  own stop token in the shell, so stopping one stops nothing else. Imports
  and Drive downloads are stopped through the same cancel as their own
  tabs.
- Reading the open library again keeps the grid on screen and works in the
  background. Only a library's first reading has the window to itself, and
  then the status line leaves that task out.
- Opening another library stops and drops the work whose answer only fits
  the library it was asked of: reading, thumbnails, look-alikes, Picasa,
  faces and what photos show. A late answer from such work is ignored.
  Exports, contact sheets, pages and collages are written from their own
  lists, so they finish. No other library opens while files are moving.
- Thumbnails made ahead report their counts while their list is held, so a
  count cannot overtake another, nor arrive after the task has ended.

## Consequences

- Checked in the real app on the 20,000-photo library:
  - Thumbnails and the look-alike comparison ran side by side, the
    comparison under "1 more".
  - Stop ended thumbnail making at once; the cache stayed at 7,736 files.
  - Stop ended the search for what photos show within a frame, saying
    "Stopped naming what photos show."
- Writing these tests found three bugs, now fixed and tested:
  - Thumbnail counts could arrive out of order and leave a bar stuck.
  - A finished reload cleared what had just been said, such as how an
    import went.
  - Opening another library during a face or content search let its
    answer land in the new library.
- The Import and Drive tabs keep their own detailed progress; the status
  line shows the same counts from every tab.
- Quick work is not a task: photo details, map tiles and grouping faces.
