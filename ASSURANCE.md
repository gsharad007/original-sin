# Assurance

Level: careful personal tool. Not audited. Pull requests and main run the fast checks; a release tag runs the deep tier. None of the workflows has run on GitHub yet.

## Guaranteed by construction

- The Takeout root and library root are different types. Only the library
  root can be a copy target.
- Copies use create-new, so an existing file can never be overwritten.
  Every copy is re-hashed after writing; a failed copy removes only its own partial file.
- The merge and imports never delete, move or rename a user file.
- In the library, a photo is moved or renamed only after the user says yes
  to a dialog naming it. A move is built not to replace a file: every new
  place is checked first, then the file is hard-linked there, which fails
  rather than replace, and the old name removed. Only on file systems
  without links is it renamed, straight after a fresh check. If a sidecar
  cannot follow, the photo is put back. Paths outside the library, and
  the app's own folder, are refused.
- Moving, renaming and binning act only on paths inside the library's own
  folder or inside a folder added to it, never stepping back up out of one.
  Taking a folder out of the library leaves its files alone. A folder is
  added only if it overlaps neither the library's own folder nor another
  added folder.
- Nothing is ever deleted outright. Moving to the trash goes through the
  operating system's own trash (the Recycle Bin on Windows, the XDG trash on
  Linux), so every file can be put back, and it too asks first. A sidecar
  shared with another photo of the same name stays.
- Tags, ratings, flags, labels, captions, places, people, rotation and edits
  (crop, straighten, red-eye, tone, colour, sharpening) are written only to
  XMP sidecars, through a partial file and a rename. Photo files are opened
  for reading only; edits are drawn from them each time they are shown or
  exported. The one exception is off until the user switches it on, or asks
  for it once: details written into JPEG, PNG, WebP, TIFF, HEIC and AVIF
  photos. Then only the XMP packet changes. The new file must hold the same
  image data byte for byte (for a PNG or WebP, the same other chunks in
  order; for a TIFF, every old byte but the packet's pointer and place; for
  a HEIC or AVIF, every other item's bytes and every other box) or nothing
  is written, and it replaces the photo through a partial file and a
  rename, keeping its times. Raw files and videos are never written.
  Edits and turns never go into a photo.
- Drive downloads use create-new too, are checked against Drive's MD5, and
  land in a staging folder; they reach the library only through the import.
- Uploads to Drive only add: each goes into a new folder the upload makes,
  with Drive's `drive.file` scope, which cannot change files the app did
  not add. Drive's MD5 of each upload must match the file sent, or it is
  reported as failed.
- Face search sends nothing. Its one request is the download of the
  recognition model from a fixed URL, kept only if its size and SHA-256
  match the published file.
- Naming what photos show sends nothing either. Its one request is the
  download of its model, checked the same way. The words it finds stay in
  the app's cache and are never written to a sidecar or a photo.
- Search by description sends nothing either. Its requests are the
  downloads of its model and vocabulary, checked the same way. The model
  file is a Python pickle, and it is read by the app's own reader, which
  rebuilds only tensors and ordered dictionaries and never makes a call
  the file names. Points stay in the app's cache.
- Reading text in photos sends nothing either. Its requests are the
  downloads of its two models, checked the same way. The words it reads
  stay in the app's cache and are never written to a sidecar or a photo.

## Proven in Lean (model of the judge and of shared albums)

- An item with an identical original is never copied.
- Running the import twice imports nothing the second time.
- At the moment tier, one library photo is claimed by at most one Takeout photo.
- A richer verdict waits for a decision and always names a strictly smaller original.
- Shared albums (ADR 0061): a photo that came from an album's Drive folder is
  never sent back to it; only files in the folder are put in the bin, and
  only our own copies; nothing is both fetched and binned; a copy that is as
  it would be made now is neither sent again nor binned. After two copies of
  the record merge, every copy either computer sent is still known as ours,
  none is both live and stale, and so none is fetched as a photo someone
  else added.

## Checked by tests

- Gherkin scenarios for judging, planning, sidecars, roots and UI flow.
- Property tests on hashing, shapes and plans.
- 3000 Lean-generated vectors replayed against the Rust judge (aspect tolerance
  boundaries, camera compatibility, richer rule at pixel level).
- 2000 Lean-generated shared-album scenarios replayed through `Share::plan`
  and `Shares::merge`: what is sent, binned and fetched, before and after
  two records merge, matches the model. They include records that break
  the model's assumptions (a copy both live and stale), which neither side
  proves anything about but both must still agree on.
- Property tests that parsers (sidecar JSON, EXIF text, hashes, sidecar names,
  archive paths) never panic and round-trip their own output.
- Mutation testing of `sin-core` with cargo-mutants: 210 mutants, every viable
  one is caught (three loop mutants end in timeouts). Run on every release tag.
- Mutation testing of `sin-engine`: 252 mutants. The first pass missed 48; after
  adding unit and integration tests and replacing constant arithmetic with
  literals, a full rerun left 2 in `restore.rs`, which a targeted rerun of that
  file then caught (73 caught, 6 unviable, 0 missed). That last rerun hit a
  kernel out-of-memory kill of one process, so treat it as strong but not clean.
  Equivalent mutants were removed by rewriting code, not by exclusions.
- Three cargo-fuzz targets: a zipped Takeout and a loose photo plus sidecar,
  each followed by a full import, and a DNG developed whole and small. A
  150 second run of each of the first two found one real bug, a panic in
  the EXIF writer crate on valid JPEG data, now replaced by an own
  header-only splice with a regression fixture; the DNG target's finding
  is below. Pull requests run a 30 second smoke of each; a release tag
  runs 20 minutes each.
- Zip reading, metadata restoration, the import ledger and the scan cache are
  exercised against real files in `crates/sin-engine/tests`.
- Headless view tests with egui_kittest, plus a manual run of the real binary.
- The library browser's model (selection, search, sorting, viewer, edits,
  tools, map, Drive) is tested as pure state; the grid, sidebar, info panel,
  menus, viewer, map and import sources are clicked through headlessly,
  including a check that the toolbar stays clear of the info panel.
- Edit recipes: tone tables never fold over, automatic fixes stretch to the
  full range, straightening fills every corner, crops keep their detail when
  scaled, red-eye only touches red pixels inside its spot, and every recipe
  round-trips through XMP. Curves pass through their points, never fold
  over and never overshoot; vignettes touch only the corners, filters and
  tints change colour the expected way, focal black and white keeps the
  circle in colour, glow lightens, soft focus leaves the middle sharp,
  grain is the same each time and keeps the light, and wide blurs on a
  shrunk copy match. Clones copy the part chosen and nothing outside
  their circle, heals hide a blemish on a gradient, the source found
  avoids busy parts, and tiny or edge patches are safe. Radial areas work
  inside or outside their circle, graduated ones fade from start to end
  and stop, and local saturation and warmth change colour. Patches and
  local areas round-trip through XMP and odd ones are refused. The curve,
  effect sliders, focal, heal, clone, radial and graduated brushes are
  driven headlessly. The crop box's dragging, aspect holding and quarter
  turns, slider previews, copy and paste, and the stand-in picture while an
  edit loads are tested, and the edit panel, crop box and red-eye brush are
  driven headlessly. Watermark letters are checked for solid strokes, soft
  edges and corner placement.
- XMP round trips keep other tools' fields; Picasa `.picasa.ini` and
  `contacts.xml` parsing, GPX geotagging, search queries, map clustering,
  export naming and the gazetteer are unit tested.
- WebP, AVIF and TIFF copies are read back, AVIF through the app's own
  decoder. Web galleries are made from test pictures and
  their pages, sizes, escaping, numbered folders and stopping are checked;
  a gallery was opened in Chromium and its grid, large view, arrow keys
  and Escape worked with no script errors. Other browsers and phones were
  not tried (ADR 0033).
- Creators and copyrights round-trip through sidecars, including ones
  written by other tools; templates set both as one undo step and survive
  a restart. Copies carry their details as XMP: JPEG, PNG, WebP and TIFF
  copies are read back by the app's own reader, the PNG check value is tested against
  the standard's, and a JPEG and a PNG copy were read by exiftool (with
  `-validate` passing) and Pillow. The place is only in copies when asked
  for, and originals are copied untouched (ADR 0034).
- A video's `moov` box is caught as it streams past to be hashed, at
  either end of the file, a byte at a time or in large chunks, with large
  box sizes and a box running to the end; files that are not boxes give
  nothing. iPhone creation dates with their offset, `mvhd` times put on a
  given clock, ISO 6709 points in three forms, `©xyz`, `loci` and model
  names are read, end to end through the scan and its cache; a version 2
  cache keeps its photos and forgets its videos (ADR 0036).
- A video giving only universal time is put on the clock of the nearest
  file within twelve hours that says both its clock and universal time,
  one from the same phone first, else on this computer's: tested at the
  twelve-hour edge, with guessed clocks and offsets past fourteen hours
  ignored, offsets rounded to the quarter hour, iPhone videos left
  alone, and by a property test that every settled clock is within
  fourteen hours of universal time and that settling again changes
  nothing. Exif offsets are read from `OffsetTimeOriginal` or
  `OffsetTime` and refused when malformed; a guessed clock is not kept
  in the scan cache, and a version 4 cache forgets the clocks it guessed
  (ADR 0052).
- Stacks are found only for files of one folder and name with a single
  JPEG or HEIC cover and raw or Live Photo partners within a day of it;
  two covers, other folders, days apart, a large video and a PNG make
  none. Files of one folder sharing Apple's Live Photo identifier are
  stacked first whatever their names; a video whose identifier differs
  from its cover's is not stacked by name, one half without an
  identifier still is, and two covers with one identifier make no stack
  by it (ADR 0053). The identifier is read from Apple maker notes in both
  byte orders, which ExifTool reads the same, refused from broken,
  foreign or non-UUID ones, read from a HEIC and a JPEG, from a MOV the
  real ffmpeg wrote, and kept through the index's cache. Stars, turns (not on the video), date shifts, renames and the
  trash reach the whole stack, edits to the picture do not, shown apart
  nothing is shared, and undo takes a step back at once. The viewer shows
  a partner in place and steps, compares, plays slides and closes from
  its cover; the toggle, the viewer's buttons (Live sends Play) and the
  details line are driven through the accessibility tree (ADR 0037).
- Videos play, pause, seek and stop at their end through the real ffmpeg,
  from any point and from the end again; the sound queue, its clock and a
  newer playing taking over are tested, and a file ffmpeg cannot read says
  why. Quick and exact trims of real clips keep the part asked for (the
  quick one from the key picture before it, the exact one to within a
  tenth of a second), report progress, take the video's sidecar and never
  overwrite; that the sound and the turn survive a trim is not tested. Stand-in programs test ffmpeg
  failing, stalling and being stopped, which removes what was written.
  The controls under the video are driven through the accessibility tree
  (ADR 0035).
- Google sign-in, Drive listing, download and upload, tiles, the gazetteer
  and the face model download run against scripted HTTP responses,
  including failures, retries, cancellation and a file that is not the
  published one. The multipart upload body is checked by a local server.
  No upload has been made to Google's own servers from the tests.
- Faces: the detector finds the one face in a portrait, both in a photo of
  two people and none in a blank picture; with the real recognition model,
  which CI downloads, the same person matches across photos and different
  people do not. The face index round-trips through its file and skips
  broken lines. Grouping, guesses, naming a group (and undoing it), picking a
  face in the viewer, which faces count as already named, and where boxes
  land under crops, straightening and turns are tested; the Tools entry,
  sidebar groups, naming bar and viewer boxes are driven headlessly. Enter
  in a name field no longer also opens the focused photo.
- Printing: where spaces fall on A4 and Letter for every layout, print
  sizes turned to fit more and shrunk when too big, photos turned, shown
  whole or cropped to fill, the PDF's pages, paper size and images, blank
  spaces for unreadable photos, cancelling, saving beside existing files and
  clearing only old PDFs from the print folder are unit tested; the dialog,
  Ctrl+P and Enter are driven headlessly. Single-key shortcuts now read Ctrl
  from the key's own event, so Ctrl+P no longer also flags photos as picked
  when Ctrl is let go within a frame.
- Speed and the screen: fitting sizes, resizing with and without
  transparency (and falling back when the fast path refuses), decoding big
  JPEGs at a half, a quarter or an eighth, grey and camera-turned JPEGs,
  and handing small or broken ones to the usual decoder are unit tested,
  as are the editor's blur spreading a dot evenly and keeping flat areas,
  thumbnails kept twice as many as a frame drew, and thousands set apart.
  The library chosen last time opening as the window does, the toolbar
  staying one row beside the info panel, and empty sections and timelines
  being left out are tested, the last two headlessly.
- Thumbnails made ahead: a thumbnail kept only when the cache lacks it,
  every photo asked for once a library opens with those shown first, the
  list handed out in order to no more than the workers allowed, a newer
  list replacing an older one without counting what the older one
  finishes, every thumbnail reaching the cache from the real loader, none
  made without a cache, and every count reaching the status line in order
  are tested.
- The thumbnail cache's limit: measuring it, trimming thumbnails of photos
  gone from the library first and oldest first, trimming the library's own
  only when over the limit and down to nine tenths, a thumbnail used lately
  outlasting an older one, making ahead no more than there is room for, a
  new limit planning again, the limit kept across libraries and launches,
  and the menu that shows and sets it are tested.
- Background work: each kind once at a time, moving files waiting for
  readers and refusing to start with the reason, counted work starting and
  ending by its count, and the work only one library could use being
  dropped when another opens are unit tested. Stopping is tested at every
  step: each kind's own stop token, imports and Drive through their own
  cancel, and saving and moving files never stopped. Also tested: reloads
  that keep the grid and what was said, late answers from dropped work
  being ignored, imports and downloads appearing in the status line and
  saying how they went, and the names shown for moving, renaming and
  trashing. The status line's first task, its "N more" menu, Stop,
  "Stopping…" and ✖ are driven headlessly.
- Copying from a phone through the Windows shell: finding and naming
  devices, copying only new files, copying half-copied files again, each
  failure listed, a device going away part way, stopping without calling
  the rest failed, unsafe paths refused, and the copies dropped and
  remembered only after an import that all went in, are tested with a
  pretend device. Running the helper program, its input, output, errors and
  being stopped are tested with a shell script. The task in the status line,
  the Import tab's buttons and what it says are driven headlessly.
- Edits at 16 bits: the tone tables at 16 bits agree with those at 8 within
  a level and keep eight middle levels more than a thousand steps apart; the
  colour step keeps fractions. A 16-bit photo keeps more than 400 of 512
  steps lying within three 8-bit levels through exposure and contrast; an
  8-bit photo's levels between bytes are kept until the single rounding at
  the end. A 16-bit PNG makes 16-bit PNG and TIFF copies, watermarked, and a
  JPEG an 8-bit one. A DNG's tone table keeps its darkest 256 steps apart
  (ADR 0041).
- The finer tools: noise reduction smooths noise and keeps an edge sharp,
  smooths colour noise more than brightness, and reaches less on a smaller
  copy; clarity widens a step between tones and leaves flat parts alone;
  dehazing raises a hazy part's contrast by half again or more and finds a
  bluish sky, and its opposite veils; box means and the dark channel's
  minimum reach the picture's edges; a picked warm colour is made grey
  within two levels, and the graphics card draws a white balance as the
  CPU does; colour by hue changes colours and leaves greys; each lens and
  perspective correction moves pixels while keeping the picture's size,
  every edge is read from inside the photo and enlarged no more than it
  needs, and each mapping is undone to within a millionth. Lens profiles
  follow each of lensfun's models and come back through them, are scaled
  to the sensor the lens was measured on, are found by every word of the
  lens's name on a mount the camera takes, chosen by crop factor when a
  lens was measured on two sensors, interpolated between focal lengths
  along lensfun's spline and between apertures by its weighting, kept
  whole in the sidecar, set on every chosen photo in one undoable step,
  and kept out of presets and pasted edits; the newest whole copy of the
  database is read (ADR 0055). The white
  balance brush asks for the colour once, drops an answer for another
  photo, and says why a colour too dark or too bright is refused; the
  colour is averaged from the photo by the shell. The sliders are driven
  headlessly (ADR 0043).
- Presets: a look leaves out the crop, straightening, red-eye, patches,
  local areas and focal circle, and giving it keeps the photo's own; a
  preset goes through its line of text and back, unknown settings and
  nameless lines passed over and nothing placed read back. Saving needs a
  name and a look, replaces one of the same name, and giving one from the
  panel or the grid's menu, and forgetting one, are driven headlessly; the
  presets are kept between runs (ADR 0044).
- Virtual copies: a copy shares its photo's file and keeps its own
  details; copies are numbered after their file's others, are found
  through their photo, move with it, are never duplicates, bursts or
  stacks, and are named apart on export. A copy's sidecar is written even
  when empty and refused when the photo is gone; only sidecars named for
  a copy count, and one without its photo is passed over on opening.
  Moving a photo carries its copies' sidecars, binning it bins them, and
  binning copies alone bins only their sidecars, inside the library. In
  the app, a copy is made, shown, edited apart from its photo, moved or
  renamed as its file once, and removed or put back when the trash
  refuses; the menu, the panel and Ctrl+' are driven headlessly (ADR
  0045).
- Deep photos: a 10-bit HEIC is decoded at 16 bits, with more levels than
  8 bits keep and within half an 8-bit step of the same decoder at 8
  bits, and its declared colours are read; 16-bit photos go onto the card
  at their depth, exactly or widened to half floats on the card: an
  untouched deep photo rounds as the CPU does, a brightened dark ramp
  keeps nearly three times the levels it keeps at 8 bits, nine recipes
  on a deep photo match the CPU, and photos kept on the card are held to
  a size as well as a count (ADR 0054).
- Edits on the graphics card: on Mesa's software renderer, which CI
  installs, an untouched photo comes back exactly. Nine recipes drawn by
  the card match the CPU within a mean of a quarter of a level at full
  size, and within 1 level when shrunk, the card blending and toning at
  full precision and rounding once as the CPU does. Red-eye and photos too
  large for the card fall back to the CPU. Software renderers are
  known by name. The viewer's loader draws through the card from a copy it
  keeps there, at most three photos, and times each kind of edit once
  against the CPU. The setting, the message naming the card, and the
  editor's line saying so are tested.
- Opening a photo from outside: a photo in the library opening in its
  viewer with every collection shown, a photo elsewhere opening its folder
  as a visit without changing the library setting, a folder visited until a
  library is chosen, and leaving a visit are unit tested. A dropped photo
  opening and "Back to your library" are driven headlessly. The command
  line, the window icon and the desktop file were checked by hand on Linux
  under X; double-clicking in Explorer depends on the installer.
- Installers and the update check: reading the newest release from
  GitHub, refusing odd tags and failed answers, comparing versions by their
  numbers, telling only of a newer version, opening its page once, turning
  the check off (an answer already on its way included) and the setting
  being saved are unit tested; the notice, the version and the switch under
  the app's name are driven headlessly. The `.deb` was built and its
  contents and desktop entry checked. The Windows installer is checked only
  by building it in the release workflow; its file associations have not
  been tried by hand, and neither installer is signed.
- Backup: copying only what is new, leaving what is already there, reading
  every copy back before it counts, keeping the earlier copy of a changed
  file aside, a deep check finding a copy that went bad, never deleting from
  the backup, refusing a missing folder or one inside the library, and
  stopping are unit tested on real folders. So are the report, the day of the
  last complete backup (and not of a stopped or failed one), and each
  library keeping its own folder in the settings. The menu, choosing a folder
  and backing up again are driven headlessly, and the shell runs a real
  backup in the background. It has not been tried against a removable disk
  by hand.
- Folders added to a library: adding, keeping and taking out, refusing a
  folder that is missing, relative or overlapping, and a library that cannot
  be written are unit tested on real folders, as is opening a library with
  an added folder (photos by full path, sidecars beside them, a folder not
  there kept in the list). Moving and binning in an added folder and out of
  it, and refusing paths outside, run on real files. The backup copies an
  added folder under `Other folders`, names one not there and refuses a
  backup inside one. The watcher is tested on real folders: photos already
  there are not news; a new photo is reported once its file stops growing,
  and once only; sidecars and hidden folders are ignored; photos and
  folders taken away, a folder made empty, and a disk plugged in and
  unplugged are all seen. The app reads the library again on news, counts
  arrivals and departures, waits when busy, and asks the shell to watch the
  folders only when they change; the Folders menu is driven headlessly, and
  the shell's watcher notices a real photo arriving.
- Collages: grids and mosaics filling their spaces in order, with and
  without gaps, the grid's rows shared out evenly and shaped like photos,
  one very wide photo still making a row, the pile's white frames, tilts
  with clear corners and shadows, black and white backgrounds, sizes for
  every shape, skipped unreadable photos, cancelling, and saving beside
  earlier collages with the new photo's facts are unit tested, as is a new
  photo joining the catalog once. Which photos are used (chosen, else all
  shown, never videos), the collage joining the library with the focus on
  it, and the dialog's choices, Cancel and Enter are tested too, the dialog
  headlessly.
- HDR merge (ADR 0057): on a made-up scene of 512 × 384 taken at 1/8, 1
  and 8 times its light, the middle exposure is found as the reference,
  shifts of (3, −2) and (−5, 4) are found exactly, and the result is cut to
  the 504 × 378 that all three cover; the same bracket saved as 16-bit
  PNGs in a library merges to that size with its progress reported in
  order, and turned a quarter it merges turned. Three identical photos
  fuse into themselves within 2 levels; on bright sky over deep shade the
  fused sky keeps the darkest photo's texture and the shade is lifted near
  the brightest photo's. One photo, photos of different sizes, an unreadable
  file and stopping each give their own message. The saved TIFF reads
  back as the same 16-bit picture, keeps the camera, lens, date and place
  but not the artist, carries the tags and caption that a rescan then
  finds, takes a new name beside an earlier merge and saves when its
  origin is gone. Which photos are merged (chosen, in the order shown,
  never videos), the count refused outside two to nine, and the result
  joining the library in focus are tested in the app, and the shell runs
  the merge in the background.
- Panoramas (ADR 0058): photos made up by a camera at a 28 mm equivalent
  turned 35° apart are placed within a pixel of where it turned, with no
  turn or scale to speak of, in any order and with the middle photo as
  the anchor (also of five); a photo leaning 3° is found within 0.3°; a
  photo let in 60 % of the light is brightened to match within 3 %; the
  panorama of three differs from the scene by under 1 % on average and
  by less than half as much as the scene a pixel off; photos taken tilting
  up make a tall panorama; one photo, a photo overlapping none of the
  others (named), a missing file and stopping each say why; progress is
  told in order; the largest covered rectangle is found on a drawn grid;
  similarities undo and follow each other; and the focal length comes from
  the 35 mm equivalent, else from the focal length and the sensor's pixels
  to the inch, else from nothing. Saved as JPEG, a made photo keeps its
  camera, lens, date and place in its EXIF and its tags and caption in its
  XMP, and one with nothing to say still saves. The app tests which photos
  are stitched, the one at a time rule, the refusal of one photo and the
  panorama joining the library in focus; the shell runs the stitch in the
  background.
- Slideshow videos (ADR 0059): when each photo is on screen, how far
  through its zoom it is, the shares of a fade (adding up to one) and the
  fades from and to black are unit tested; a card holds the whole photo
  centred over a dim copy of itself; zooms go from the whole card to its
  middle, in and out in turn; and fades mix in whole numbers. With the real
  ffmpeg, a slideshow of three photos of solid colours (with an unreadable
  one passed over) lasts nine seconds at the size asked for, shows each
  photo's colour in the middle of its turn and counts the photos done; a
  second takes the next name; music shorter than the video is heard again
  near its end and fades out, and no file without sound is left; stopping,
  photos none of which can be read, and music without sound each say why
  and leave nothing behind. The app tests the dialog's settings and which
  photos are used, drives the dialog headlessly, and the shell makes a
  slideshow in the background.
- Shared albums (ADR 0060): the plan for a shared album is unit tested:
  every photo of a new share is sent; an album in step with its folder
  does nothing; a changed photo is sent again and its old copy binned, one
  taken out of the album has its copy binned, and a copy gone from the
  folder is sent again; photos family added are fetched once and never sent
  back; each person is told once; and two copies of the record merge
  without losing either. A copy's hash changes with its photo, edits,
  details and settings, not with the export folder. Drive's sharing and
  binning requests are checked, and a copy already gone from Drive counts
  as binned. Against a scripted Drive the shell makes the folder, shares it
  with the one person not yet told, bins the old copy, sends the new photo
  and saves the family's photo in `Shared albums/Trip`, and a photo that
  cannot be read is told while the rest is kept. The app tests the dialog
  (addresses needed, those already shared shown), which photos and videos
  go and how, that a deleted album is left alone, stopping, taking in what
  family added with people added meanwhile kept, an answer for another
  library ignored, the sign-in handed over or asked for, and the notice;
  the dialog and the album's menu are driven headlessly.
- Synced libraries (ADR 0060): conflict copies are recognised by the names
  Dropbox, Nextcloud, ownCloud and Syncthing give them, and other names
  are not. A sidecar changed on two computers keeps the newer stars and
  the tags of both, and an older copy does not win; two copies of the
  albums keep the photos of both; the added folders keep every line of
  both; photos, other hidden folders and files the app does not keep are
  left alone; a copy with no file takes its name; copies in added folders
  are merged; and a bin that refuses is told while the merge stands.
  Opening a library tells how many files were merged.
- Events: where runs split, the 8-hour gap itself, the five-photo
  minimum, photos with only a file date or only a universal time, the town
  an event is named after and how its days are written are unit tested;
  the Events list and choosing one are driven headlessly.
- What photos show: ImageNet class names, the plainer names given to
  misleading ones, the everyday words and their class ranges, both
  thresholds and the order of words are unit tested. With the real model,
  which CI downloads, a photo of an astronaut shows a space shuttle and a
  photo of two people in suits shows a suit and clothes. The index
  round-trips through its file and skips broken lines; `thing:` searches,
  the Things collection and counts, the Tools entry, the sidebar list and
  the info panel line are tested, the last three driven headlessly.
- Corrections to the models' guesses: words taken off and faces taken out
  of groups round-trip through the indexes, leave a face out of every
  group, undo and redo, survive a search that finishes afterwards (and are
  then saved again), and are saved in turn by the writer thread, whose
  failure is reported. The details' crosses, the group bar's "Not this
  person" and the photo menu's are driven through the accessibility tree
  (ADR 0038).
- AVIF: five pictures saved by libavif 1.4 and ffmpeg (a quarter turn, a
  turn and a mirror, premultiplied alpha in video levels at 4:4:4, grey
  4:0:0, and 10-bit 4:2:2 Display P3 in video levels) decode within 2
  levels of libavif's own output at 8 bits, and the 10-bit one within 1 of
  its samples worked out by the BT.709 matrix it names (libavif's libyuv
  path gives blue 10 levels weaker). The Display P3 one comes out in sRGB
  within 4 levels of LittleCMS. The file's boxes (profile, colour
  description, turns, mirrors, wide and narrow property indices, boxes
  sized to the end of the file or by 64 bits, cut-off boxes) are read in
  tests; broken, cut-off and HEVC files give nothing. The scan reads an
  AVIF's Exif date and camera and its upright size, and the app's own AVIF
  exports read back. A fuzz target decodes any bytes as AVIF, built
  without debug assertions as the app is. It found a file whose `ftyp`
  box claimed exabytes, which had avif-parse ask for that much memory;
  boxes that claim more than holds them, counts with no room behind them
  and item pieces adding up to more than four times the file are now
  refused before the file's items are read, and a test builds each. Ten
  minutes more of it, 270,000 runs, found nothing (ADR 0040).
- AVIF items, grids, animation and high dynamic range (ADR 0056): with
  avif-parse replaced by the app's own item reader, the five fixtures
  above decode byte for byte as before. A 3 × 2 grid from avifenc 1.0.4
  cut to 180 × 120 decodes within 2 levels of libavif 1.4 across its
  seams, a 2 × 2 grid with an alpha grid within 1, a clean aperture within
  1 of libavif's picture cut the same way, and the first frame of animated
  AVIFs from Pillow 13 and ffmpeg 6.1 within 2 and 3; read from its track
  instead, the first frame is the same. Files built item by item check
  items kept in `idat`, a gain map's tone-mapped item as the primary one
  (its base shows), and grids a tile short, not covering their size, with
  a tile of no stated size, of no size or of an unknown version, all
  refused. Sizes, alpha planes (not gain maps) and light levels (`clli`
  before `mdcv`, nought not known) are read. Bringing PQ and HLG down is
  tested by what it must do, there being no one right answer: grey steps
  stay distinct and grey, the brightest held comes to white, dim light is
  kept, a file's own brightest is believed, HLG's three-quarter signal
  matches PQ's 203 nits, bright orange keeps its proportions, BT.2020's
  green comes in whole, and the spline has no jump at its knee; a 10-bit
  PQ AVIF from avifenc and a 10-bit HLG HEIC from libheif go through the
  whole decoding. Fuzzing with debug assertions found the decoder given
  empty data, which re_rav1d aborts on; it is refused. Ten minutes more on
  three processes, 157,000 runs, and every input of the corpus once again
  found nothing else, the slowest input taking 0.7 s. All 31 inputs those
  runs stopped on were re_rav1d's debug check of its shared buffers
  failing in its CDEF filter, now and then, as its threads race: 30 do
  so again when replayed, the last did not in 240 tries. The slice it
  checks starts two pixels left of a block at the picture's edge, which
  it never reads. Release builds and CI's fuzzing (no debug assertions)
  do not check. With `RUST_BACKTRACE` set, that check takes a backtrace
  at every borrow and a fuzzing run crawls.
- Details written into photos: a JPEG gains its XMP segment after Exif or
  has its own replaced, a PNG gains an `iTXt` chunk after `IHDR`, and both
  keep their picture, other packet properties (a panorama's) and a single
  packet; writing again changes nothing. Edits and turns stay out. WebP,
  cut-off files, files with no picture, bad PNG CRCs, compressed packets,
  oversized packets and read-only files are refused. A written photo keeps
  its modified time, leaves no partial file, and its new hash is noted
  before the rename; a library opened afterwards still knows it by its first
  hash. The writer's count and its notice for one or several failures, the
  switch, the once-only button, the JPEG-and-PNG-only filter and the menu
  are tested, the menu driven headlessly. A camera-style JPEG (with EXIF,
  GPS, orientation and a GPano packet) and a PNG written by the app were
  read back with ExifTool: stars, tags, caption, creator and copyright
  showed, EXIF and GPano were unchanged and the pixels were identical
  (ADR 0039).
- Search by description: the pickle reader is tested on a hand-written
  checkpoint with float and half tensors, skipped storages, every value it
  knows, a call to `os.system` that is recorded and not made, and broken
  files. Strided tensors, the tokenizer's merges and truncation, picture
  preparation and point storage (round trip, foreign and broken files)
  are unit tested. With the real model, which CI downloads, a photo of an
  astronaut and one of two men in suits each match their own of four
  descriptions, and a photo is looked at, kept in the cache and found by
  a description. Ranking within 0.07 of the best, filters still applying,
  waiting for the description's point, looking at each photo once and
  turning Describe off when the model is gone are tested in the app's
  model; the switch and the Tools entry are driven headlessly.
- Near-duplicates by description: only photos taken within 15 minutes of
  each other are paired, at most 50 after each; videos, virtual copies,
  stacked files, photos not looked at and identical files are never
  compared; the pairs join the copies and look-alikes, are found again
  once the model has looked at more photos, and two shots of a scene
  lean together while another photo does not (ADR 0046). The threshold
  was set on real photos altered by hand, not tested on real
  near-duplicates.
- Labels from the description model: a point just like one of a label's
  descriptions earns that label alone, a garden's or a point like
  nothing earns none, the kept descriptions' points must match a
  fingerprint of the descriptions, and with the real model, which CI
  downloads, each label's first description is read again and matches.
  Words from elsewhere come after the naming model's, once each, and stay
  off once taken off; the words taken off are kept in the cache and
  undone; "people" joins where faces are found and comes off like any
  word (ADR 0047). No label fired on 16 real photos; the labels for
  babies, birthdays, weddings, Christmas, fireworks, night and snow were
  not tried on real photos of them.
- Details photos hold: a JPEG's packet is believed before its IPTC and
  Windows' EXIF tags, which fill the gaps; keywords come once each; a phone's
  gain map, a TIFF's packet outside tag 700 and stand-in credits are
  ignored; Latin-1 and UTF-8 IPTC, Windows Photo Gallery's people and
  broken headers are tested, and random bytes after a JPEG's start never
  break the reading. The scan cache keeps what photos say, reads version 3
  photos again and keeps its videos; a photo with a sidecar is told by the
  sidecar alone, and taking off the last thing a photo said writes an empty
  one (ADR 0049).
- Lightroom's edits: a typical edit's settings come to the recipe they
  should, slider by slider; settings already applied, settings that change
  nothing, and sliders past this app's ends are tested; a crop is left out
  when tilted, turned or whole; a Lightroom sidecar is shown until this
  app's recipe is written, after which its own recipe, marked, is believed
  and Lightroom's settings stay in the sidecar; settings inside a photo are
  said for it. No file written by Lightroom was on hand, and the scales
  were not compared picture to picture (ADR 0050).
- Red eyes found automatically: no red pupil is found on the four real
  portraits on hand; red pupils painted on them, with a glint, are all
  found near where they were painted and covered by their fixes; red
  light, big red things, red lines and faces too small are none. The
  fixes land on the camera picture whichever way the photo was turned,
  pupils already fixed are not fixed twice, and what is found is undone
  in one step (ADR 0048). Real photos with red-eye were not tried.
- Colour management: Display P3 and Adobe RGB colours come out deeper
  in sRGB, transparency and 16-bit pictures included; sRGB, broken and
  grey profiles and grey pictures are left alone; a camera's Adobe RGB
  Exif without a profile is believed. A JPEG carrying Display P3 is
  decoded into sRGB whole and scaled. Screens: Display P3 and a profile
  file turn photos and not map tiles, unreadable or grey profiles say
  why, the old thumbnail folder goes, the setting round-trips, and the
  Tools menu is driven headlessly.
- Text in photos: joining the finder's map into lines and growing them
  back, fitting a picture into the finder's square, splitting lines into
  words at gaps (light on dark too, rules left out), preparing a word for
  the reader and reading its scores (blanks, repeats, unsure and unknown
  letters) are unit tested. With the real models, which CI downloads, a
  photo with a sign reads exactly "fresh", "bread", "bakery" and "1987",
  a photo with no writing reads at most two words, and the library's and
  the app's read and keep paths are run. The words file round-trips,
  `text:` searches, reading each photo once, late answers and failures
  are tested; the Tools entry and the info panel line are driven
  headlessly.
- Culling help: the four test portraits' open eyes read as open and the
  same faces with eyes painted shut as shut; a wink, small faces and flat
  patches are not counted. The test photos measure sharp and blurred
  copies blurry, one busy part does not make a photo sharp, and big
  pictures measure alike at any size. Bursts by camera and time, the
  best of each, the Blurry, Eyes shut and Bursts collections, `is:`
  searches, the cache, judging each photo once, late answers, keeping
  the best and undoing it are tested; the Tools entry, the sidebar rows,
  the Bursts row's menu, the toolbar button and the info panel line are
  driven headlessly.
- A picture that claims to be bigger than a gigabyte once decoded is
  refused before any memory is set aside: the fuzzer found GIFs of a few
  hundred bytes asking for 12 GB. They are kept as fuzz seeds.
- The DNG developer (`crates/sin-raw`) has its own fuzz target. Its first
  run found a TIFF tag type (text or signed bytes) that sent reading a
  number round in a loop until the stack overflowed; fixed, with a test,
  and the file kept as a seed. A file claiming more samples than its data
  could hold is refused before memory is set aside, and no more than 64
  directories are tried. The same target develops CR2, NEF and ARW files,
  fitted to a made-up preview, with a made-up file of each among its
  seeds.

## Coverage

Line coverage is 97.5% (`coverage-baseline`). CI fails if it falls, and fails
if it rises until the baseline is raised, so gains are kept. The native file
dialogs, the folder and browser opener, `main`, and the real HTTP client are
the main untested code.

## Not covered

- The proofs cover the Lean model, not the Rust source. The model leaves out
  the byte-size half of the richer rule, path ranking and ledger aliases.
  The shared-album model leaves out the people, who is told, the folder and
  the Drive calls; the vectors tie it to the Rust only on the cases they
  draw, small records of up to four photos.
- Minimum system is Ubuntu 26.04, Windows 10 and x86-64-v3. Local runs use a
  different Linux; the 26.04 and Windows runners are only exercised in CI.
- Windows runtime is untested here; CI lints, builds and tests it.
- Metadata is restored only into JPEGs that have no EXIF. Files with EXIF, PNG,
  HEIC and videos keep their bytes and only get the modification time back.
  Windows creation time is not set.
- The scan cache trusts size and modification time (and the CRC for zip
  entries). A file edited without changing either is read stale.
- Look-alike matching is a 64-bit difference hash: it handles resizing,
  recompression and rotation, not crops or heavy edits. Once the
  description model has looked at the photos, a scene shot again within 15
  minutes is gathered too, cropped or lit differently (ADR 0046). It
  hashes the file as it is, not as edited.
- Edits are this app's own: Lightroom, darktable and digiKam keep the `sin:`
  fields but do not draw them, and this app does not draw theirs. Red-eye is
  found only in faces the face finder sees; others are fixed where
  clicked (ADR 0048). Lens profiles matched lensfun 0.3.4's own library on
  five real lenses at five points each (positions within 0.044 pixels,
  fringes within 0.0005, light within 0.07 %), but were not tried on real
  photos, nor on Windows, where the database is looked for in darktable's
  and RawTherapee's folders; fisheyes are not made rectilinear (ADR 0055).
  The finer tools set by eye have not been compared with other programs'
  on real photos (ADR 0043). Edits work at 16 bits a
  channel on the CPU and on the card; 8-bit HEIC photos gain only the
  rounding done once, and raw files read only through their embedded
  preview are edited at its 8 bits (ADR 0041, ADR 0054). The deep upload
  was tried on Mesa's software renderer only, with the half-float path
  forced, not on a real graphics card.
- Nothing here has talked to the real Google, OpenStreetMap or GeoNames
  servers; those paths are tested only against recorded-shape responses.
- Phone detection was checked against folder layouts, not real phones.
  Windows phones and cameras on MTP or PTP are reached through the Windows
  shell by PowerShell. A pretend device tests everything around it, and on
  Windows CI the real scripts find and copy from a folder laid out like a
  phone. No real phone or camera has been tried on Windows; see
  `docs/adr/0022-phones-on-windows.md`.
- Thumbnails and the viewer decode JPEG, PNG, WebP, GIF, BMP, TIFF,
  HEIC/HEIF and AVIF, develop DNG raw files from their sensor data, and show other
  camera raw files (CR3, ORF, RW2, RAF, PEF) through the largest JPEG
  preview embedded in them. Canon CR2, Nikon NEF and Sony ARW files are
  developed from their sensor data, their colours fitted to that preview
  (ADR 0042): on a Canon 400D and 5D Mark II CR2 and a Nikon D3S lossless
  NEF they came within 1.4 to 4.9 levels on average of the camera's own
  JPEG. No real lossy NEF or ARW of any kind was tried; made-up files of
  each kind are tests. DNG development was checked
  against LibRaw (through rawpy): a Canon 5D Mark II raw file turned into
  DNG by PiDNG, stored as it is and as lossless JPEG, developed the same
  either way and matched LibRaw's picture closely (luminance correlation
  0.994, the same colour cast); small made-up DNGs from PiDNG are kept as
  tests. No DNG from a phone, a camera or Adobe's converter was tried, so
  the forward matrices, lens corrections and maps such files carry are
  untested and unused (ADR 0032). HEIC was
  checked against libheif 1.17 on the Nokia conformance files, libheif's
  example and generated photos, not on a corpus of real phone photos; 10-bit
  HEIF goes through a fallback decoder that differs slightly from libheif.
  See ADR 0010. AVIF was checked against libavif 1.4 (through Pillow) on
  five made-up 64 × 48 pictures, not on photos from phones or cameras or
  on the AV1 conformance streams. Animated AVIFs show their first frame
  and do not play; a gain map is not applied, so a photo whose base is of
  high dynamic range shows the app's tone mapping, not its author's; HDR
  screens are not used; and the tone mapping was judged by its properties
  on made-up ramps, not against photos or another program (ADR 0056). The
  decoder (re_rav1d, a 2024 fork of rav1d built without assembly) leaks 48
  bytes a decoded picture and is slower than dav1d (ADR 0040).
- HDR merge was tested on made-up scenes, not on brackets from cameras.
  Nothing that moves between frames is removed, so it shows as a faint
  double, and turns between frames are not lined up (ADR 0057).
- Panoramas were checked on made-up photos and on two sets of OpenCV's
  test photos (six of a river, six of a flat map), judged by eye, not on a
  collection of phone and camera panoramas or against another stitcher.
  Moving subjects, parallax, lens distortion and vignetting are not
  handled, a full circle is not closed, fisheyes are not supported, and the
  result is an 8-bit JPEG of at most 40 megapixels (ADR 0058).
- Slideshow videos were checked with ffmpeg 6.1 and libx264 on Linux, with
  tests at 64 × 48 and one 1080p video of twelve photos looked at by eye.
  They were not played on phones or televisions, and the MPEG-4 Part 2
  fallback for an ffmpeg without libx264 was not tried. The zoom always
  heads for the middle, there are no titles, and colour is 8-bit at
  standard dynamic range (ADR 0059).
- Shared albums were not run against the real Google Drive from the
  computer they were written on, only against a scripted one; family
  members' changes to copies, their comments and photos they later remove
  are not brought back, and updating is only on demand. Synced libraries
  were not tried with a real sync service: conflict copies are known by
  name only, and OneDrive's, iCloud Drive's and Google Drive for desktop's
  are not recognised. Two computers changing one caption keep the newer
  (ADR 0060).
- Video frames need an `ffmpeg` program on the PATH or beside the app; it is
  run with a 20-second limit, a 64 MiB output cap and the path passed as a
  `file:` URL. Without it videos show a play mark and play in the system's
  own player. Playing and trimming were tested on clips ffmpeg 6.1 made
  itself (with and without sound, and turned a quarter), not on a
  collection of real phone and camera videos; hardware decoding was not
  tried on a real graphics card, and no test plays sound aloud (ADR 0035).
  Video dates, places and cameras are read from MP4, MOV, M4V and 3GP
  files only, and were checked on boxes built in the tests and a clip
  ffmpeg made, not on files from real phones. A video from a phone other
  than an iPhone with no photo stating its clock within twelve hours is
  put on this computer's clock; the clocks of the others were worked out
  only on files built in the tests (ADR 0036, ADR 0052).
- Stacks were checked on catalogs built in the tests, not on a real camera
  card or iPhone export. Live Photo identifiers were read from maker
  notes and videos built in the tests, not from a real iPhone's files; a
  Live Photo whose halves carry no identifier, or are in two folders, is
  paired by name only (ADR 0037, ADR 0053).
- Details written into photos were read back by ExifTool only, not by
  Windows Explorer, Google Photos or a phone, and were tried on made-up
  photos rather than files straight from cameras: WebP and TIFF files
  made by Pillow, HEIC files by libheif and AVIF files by libavif, which
  ExifTool validated and libheif, Pillow and ImageMagick decoded to the
  same pixels after writing (ADR 0051). Raw files are not written. Details other programs put in a photo are read only while it
  has no sidecar; after that the sidecar is the record (ADR 0049). No
  photo written by Lightroom, Windows, Picasa or a phone was tried; their
  packets, IPTC records and EXIF tags were made to the specifications. A
  date fixed in the app goes in as XMP only and
  the EXIF date is left as it was. Clearing the app's cache forgets which
  hashes were rewritten, so those photos are scanned as new content. A
  rewrite that keeps the file's size is not noticed by the scan cache (see
  above), which still gives the first hash, so nothing is lost (ADR 0039).
- Face grouping was checked on four public-domain portraits and photos of
  the people in them, and in the real app on seven photos of three people,
  not on a family collection. It suggests only; nothing is named without the
  user. Children, faces turned away, faces under about 40 pixels across at
  the 1600-pixel working size, and people rare in the model's training
  photos are told apart less reliably. A video is searched on the frame
  its thumbnail shows: a clip ffmpeg made of a portrait has the face where
  the portrait has it, and faces coming in later are not found. A face
  taken out of a group is grouped with no one, so a second person mixed
  into a group is named one face at a time (ADR 0038). The
  model download was checked with curl from here; the app's own HTTP client
  could not reach GitHub through this environment's proxy, so that path ran
  only as a failure, which the app reported and searched without grouping.
- Naming what photos show was checked in the real app on 13 photos (a
  baboon showed as "animal, baboon, monkey"), not on a family collection.
  ImageNet has no person, baby, birthday or sunset; those come from the
  faces found and the description model instead (ADR 0047). The model is wrong about one photo in five on ImageNet's own
  test photos and more often on everyday ones; a wrong word is taken off by
  hand, and comes back if the cache is cleared (ADR 0038). The model
  download was checked with curl, as the
  face model's was.
- Printing was checked in the real app: 13 photos, four to an A4 page,
  cropped to fill, made four pages that poppler read and drew as expected.
  No printer was reachable here, and no PDF viewer was installed, so the
  hand-over to the viewer ran only as a failure, which the app reported.
  Colour management is left to the viewer and printer: photos go in as
  plain sRGB JPEGs.
- Speed was measured, not only tested: release builds on four cores, a
  20,000-photo library on disk, 200 12-megapixel JPEGs and 100,000 photos
  in memory driven through the app's state and view without a window. The
  figures are in `docs/adr/0017-speed-and-a-quieter-screen.md`. The real
  app ran under a virtual display with software rendering, so its frame
  rate and its 180 MB (58 MB of it the software renderer's LLVM) say
  little about a machine with a graphics card; the app's own threads used
  a tenth of the CPU the renderer did while scrolling. No real camera
  card, phone or network drive was timed, nor any HEIC or raw photo.
- Thumbnails made ahead were timed in the real app on an empty cache:
  20,000 in 33 to 40 s on two workers, memory steady at 164 to 178 MB, and
  a screen of 48 new thumbnails still about 60 ms. One launch straight
  after a long build stalled for about 35 s and did not do so again in
  nine more; see `docs/adr/0018-thumbnails-made-ahead.md`.
- Trimming was checked in the real app: with a 200 MB limit, the 20,000
  thumbnails (312 MB) came down to 12,095 (188.7 MB) within two seconds of
  opening. That check found the limit being reset whenever a library
  opened, now fixed and tested.
- Background work was checked in the real app on the 20,000-photo
  library. Thumbnails and the look-alike comparison ran side by side, the
  comparison under "1 more". Stop ended thumbnail making at once (the cache
  stayed at 7,736 files) and the content search within a frame. The content
  model could not download here; the status line showed the reason. See
  `docs/adr/0020-background-work-in-one-place.md`.
- Graphics card speed was timed only on Mesa's llvmpipe, the one adapter
  here, which is slower than the CPU: 43 ms against 26 ms for exposure and
  1.03 s against 0.13 s with sharpening on a 12-megapixel photo. No real
  graphics card was timed, which is why the app times both ways before
  using one. See `docs/adr/0021-edits-drawn-on-the-graphics-card.md`.
- Collages were checked in the real app: a 3:2 mosaic of the 13 photos on
  white, and a square pile of 14 on black, were saved as `Collage.jpg` and
  `Collage (2).jpg`, appeared in the grid with the focus on them, and looked
  as intended when opened.
- Edits made by other programs while the app runs are seen after Reload.
- Fuzzing was short (a few minutes in total). No Kani: its model checker
  downloads from GitHub, which this environment blocks.
