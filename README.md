# Original Sin

A photo library manager for people who never want an original touched:
import from phones, cameras, Google Drive and Google Takeout, then browse,
rate, tag, caption, map, edit and export.

The rule is one line: originals always win. Imports only add what the
library does not already have, and never delete, move or overwrite
anything. Files move, are renamed or go to the system trash only when you
ask, and each time the app asks you first.
What you say about a photo, and every edit you make to it, goes in an XMP
sidecar next to it. Nothing goes inside a photo unless you switch on
writing details into photos, and even then the picture itself is never
changed.

## Install

Each release has:

- Windows: `original-sin-<version>-windows-x86_64-setup.exe`. It installs
  for you alone, without an administrator, adds a Start menu entry, and
  offers "Open with Original Sin" for photos. It is not signed yet, so
  Windows SmartScreen may say the publisher is unknown: choose "More info",
  then "Run anyway". A zip of the bare program is there too.
- Linux: `original-sin_<version>-1_amd64.deb`, for Ubuntu 26.04 and newer
  (`sudo apt install ./original-sin_*.deb`). It adds the app to the app list
  and to "Open with" for photos. A tarball of the bare program is there too.

Once as it opens, the app asks GitHub whether a newer version is out, and
says so in the top bar; nothing is downloaded or installed by itself. Click
the app's name to see its version or turn this off. See
`docs/adr/0024-installers-and-update-check.md`.

## Use it

```bash
cargo run --release -p original-sin
```

Three tabs:

- **Library**: pick your photo folder, and add more from anywhere on the
  computer (Tools › Folders), such as a second disk; their photos are shown
  together and stay where they are. Photos copied into any of them while the
  app is open show up by themselves. Collections down the left, the
  thumbnail grid in the middle, details on the right. Double-click or Enter
  opens the viewer. See `docs/adr/0027-several-folders-watched.md`.
- **Import**: copy in photos from a phone or camera (anything mounted with a
  `DCIM` folder, and on Windows phones and cameras on a USB cable too), from
  a Google Drive folder, from a Takeout, or from any folder. All of them go
  through the same originals-win merge. On Windows, a phone's new photos are
  copied off it first, and only new ones next time (see
  `docs/adr/0022-phones-on-windows.md`).
- **Map**: where the shown photos were taken, on OpenStreetMap. Click a
  cluster to see its photos; right-click to place the chosen photos there.

To open one photo, give it to the app: `original-sin photo.jpg`, or drop it
on the window, or double-click it once the installer has registered the app.
A photo in your library opens in its viewer. A photo anywhere else opens its
folder as a visit, with "Back to your library" at the top, and your library
setting stays as it was (see `docs/adr/0023-opening-a-photo-from-outside.md`).

## What it does

- **Browse**: a grid that stays smooth at a hundred thousand photos, sort by
  date, name, rating, size or folder, thumbnail size slider, and a full-screen
  viewer with zoom, pan, slideshow, and compare of up to four photos zoomed
  and panned together; the photos either side load ahead. Phone HEIC,
  camera HEIF (`.HIF`) and AVIF photos are decoded in Rust, with no C
  library: AVIFs stored as grids of tiles show whole, an animated AVIF
  shows its first frame, and photos of high dynamic range (PQ or HLG) are
  brought down to the screen's range rather than clipped, while gain-map
  photos show their ordinary picture
  (`docs/adr/0056-avif-items-and-high-dynamic-range.md`). DNG
  raw files (from phones, Leica, Pentax, or any camera through Adobe's free
  DNG Converter) are developed from what the sensor recorded, in Rust,
  with the camera's own colours and white balance. Canon CR2, Nikon NEF
  and Sony ARW files are developed too, their colours fitted to the JPEG
  the camera put inside them; other camera raw files show through that
  JPEG. See `docs/adr/0032-raw-development.md` and
  `docs/adr/0042-raw-files-of-other-cameras.md`.
- **Stacks**: a RAW+JPEG pair, or a Live Photo and its video, shows as one
  photo, marked RAW, LIVE or RAW+LIVE. Stars, tags, places, dates, moves,
  renames and the trash reach every file of it; the viewer switches to the
  raw file or plays the Live Photo in place. "Stack pairs" shows them apart
  (see `docs/adr/0037-stacks-of-raw-jpeg-pairs-and-live-photos.md`). A Live
  Photo's halves are paired by the identifier Apple writes in both, so
  they stay together when renamed apart, and a video that only shares a
  name is left alone (see `docs/adr/0053-live-photos-paired-by-their-identifier.md`).
- **Videos**: phone and camera videos (MP4, MOV, M4V, 3GP) are dated,
  placed and named by what they say of themselves, so they sit with the
  photos taken beside them (see `docs/adr/0036-video-dates-places-and-cameras.md`).
  A video from an Android phone or a camera, which gives only universal
  time, is put on the clock of the photos taken nearest to it, so one
  taken abroad shows at the time there
  (see `docs/adr/0052-videos-on-the-clock-of-the-photos-beside-them.md`).
  With [ffmpeg](https://ffmpeg.org) installed, videos show a
  frame in the grid and play in the viewer with their sound, decoded on the
  graphics card where it can. Mark the part to keep and save it as a new
  video beside the old one, which never changes: a quick cut loses nothing,
  an exact cut starts on the very picture marked. The copy keeps the
  video's stars, tags and caption. Without ffmpeg, videos open in your own
  video player. See `docs/adr/0035-video-playback-and-trimming.md`.
- **Colour**: photos in Display P3 (iPhones), Adobe RGB or any other
  profile are turned into sRGB as they are read, so they show, export and
  print with their real colours. Tools › Screen colours suits a wide-gamut
  screen (Display P3) or a calibrated one (its ICC profile). See
  `docs/adr/0029-colour-management.md`.
- **Collections**: all photos, favourites, picked, rejected, untagged, no
  place, no date, on this day, copies and look-alikes; albums and saved
  searches; a year and month timeline; events, found from runs of photos
  taken within hours of each other; folders, tags (nested, like
  `Places/France`), people, unnamed faces, things photos show, cameras, and
  countries and towns.
- **Judge**: 0-5 stars, pick and reject flags, colour labels, favourites and
  lossless rotation, on one photo or every chosen photo at once.
- **Edit**: Picasa's basic fixes and tuning without touching the file: crop
  (any shape or 1:1, 4:3, 3:2, 16:9, 5:4), straighten, red-eye (the red
  pupils of the faces found are fixed when the tool is chosen; see
  `docs/adr/0048-automatic-red-eye.md`), I'm feeling lucky, auto contrast
  and auto colour, exposure, contrast, shadows, midtones, highlights,
  black and white points, saturation, warmth, sharpening, black and white,
  and sepia. Healing and cloning for
  blemishes; radial and graduated areas with their own exposure,
  saturation and warmth; a tone curve to drag points on; and Picasa's
  effects: vignette, glow, soft focus, film grain, tint, filtered black and
  white and focal black and white (see `docs/adr/0030-more-editing.md`).
  White balance picked by clicking something grey; hue, saturation and
  lightness for each of eight bands of colour; noise reduction, clarity
  and dehazing; and lens and perspective corrections for distortion,
  converging lines, dark corners and colour fringes (see
  `docs/adr/0043-finer-editing-tools.md`). **Use lens profile** corrects
  the chosen photos as their lenses were measured, from the lensfun
  database that darktable, RawTherapee or the system's packages install;
  it is not shipped with the app (see
  `docs/adr/0055-lens-profiles-from-lensfun.md`).
  Sliders show their effect as they move; hold a button to see the original; copy one photo's edits and paste
  them on others, or apply a one-click fix to every chosen photo. Keep a
  photo's look as a named preset and give it to others in one click, each
  keeping its own crop (see `docs/adr/0044-edit-presets.md`). Make a
  virtual copy (Ctrl+') to give one file another set of edits, stars and
  tags, kept in a sidecar of its own; copies move with their photo and can
  be removed alone (see `docs/adr/0045-virtual-copies.md`). Thumbnails,
  the viewer, the histogram, contact sheets and exports all show the edits.
  Edits are worked at 16 bits a channel and rounded once, so strong ones
  do not band, and DNGs and 16-bit PNG and TIFF photos keep their depth
  in PNG and TIFF copies (see `docs/adr/0041-edits-at-16-bits.md`).
  See `docs/adr/0009-non-destructive-editing.md`.
- **Faces**: Tools › Find and group faces finds the faces in every photo,
  and in the frame each video's thumbnail shows, on this computer and
  gathers unnamed look-alikes under Unnamed faces. Name a
  group in one go, or take the offered guess when it looks like someone
  already named. "Not this person" takes the chosen photos' faces out of a
  group the model got wrong, before it is named. In the viewer, N or the
  Faces button outlines faces; click
  an unnamed one and type their name under People. Names go into the
  sidecar as standard face regions. The first search downloads a 39 MB
  recognition model from OpenCV's model collection on GitHub; no photo
  leaves the computer. See `docs/adr/0011-faces.md`.
- **What photos show**: Tools › Find what photos show names what is in each
  photo (dog, beach, car, church, mountain and about a thousand more) with a
  model on this computer. Search finds them by those words and the sidebar
  lists them under Things. A wrong word comes off with the cross beside it
  in the details (see `docs/adr/0038-correcting-the-models-guesses.md`).
  The words stay in the app's cache, not in the
  sidecars. The first run downloads a 103 MB model from OpenCV's model
  collection on GitHub; no photo leaves the computer. See
  `docs/adr/0013-content-search.md`.
- **Search by description**: Tools › Learn to search by description looks at
  every photo once with an open CLIP model on this computer. Then turn on
  ✨ Describe beside the search box and type what you remember, such as
  `kids on a beach at sunset`: the photos most like it come first, and
  filters such as `year:2023` still apply. The first run downloads a 607 MB
  model from the OpenCLIP project on GitHub; no photo leaves the computer.
  See `docs/adr/0026-search-by-description.md`. Once photos have been looked
  at, Copies and look-alikes also gathers a scene shot again within 15
  minutes, even cropped or lit differently (see
  `docs/adr/0046-near-duplicates-by-description.md`), and Things gains
  baby, birthday, sunset, wedding, christmas, fireworks, night, snow,
  screenshot and document, with people wherever faces were found (see
  `docs/adr/0047-labels-from-the-description-model.md`).
- **Text in photos**: Tools › Read text in photos reads the words written
  in each photo (shop signs, street names, race numbers, menus) with models
  on this computer. Search finds them, or `text:bakery` for only those; the
  info panel shows what was read. Straight writing in Latin letters and
  digits is read best. The first run downloads 37 MB of models from
  OpenCV's model collection on GitHub; no photo leaves the computer. See
  `docs/adr/0028-text-in-photos.md`.
- **Keepers**: Tools › Find blurry photos, shut eyes and bursts judges
  each photo on this computer, with nothing to download. The sidebar then
  lists Blurry, Eyes shut and Bursts (shots taken one after another, the
  best of each marked); Keep the best of each burst rejects the rest, and
  can be undone. Search with `is:blurry` and `is:blinking`. See
  `docs/adr/0031-culling-help.md`.
- **Files**: move the chosen photos to another folder in the library, rename
  one, or rename many with a pattern such as `{date}-{seq}` with the new
  names shown before anything happens, and move photos to the system's
  trash. Sidecars go along, albums follow, nothing already there is
  replaced, and every one of these asks first. See
  `docs/adr/0012-file-management.md`.
- **Undo**: every change to photos and albums can be undone and redone.
- **Camera details**: exposure, aperture, ISO, lens and the rest, with a
  histogram.
- **Fix dates**: shift the chosen photos' times (a camera set to the wrong
  time zone) or set them outright; the correction goes in the sidecar.
- **Describe**: tags, people, captions, places by latitude and longitude,
  albums, and the creator and copyright, which can be saved as named
  templates and set on many photos at once. See
  `docs/adr/0034-creator-copyright-and-copies.md`.
- **Details in files**: Tools › Details in files writes stars, labels, tags,
  captions, people, places, dates, creator and copyright into JPEG, PNG,
  WebP, TIFF, HEIC and AVIF photos as well as their sidecars, for programs
  that do not read sidecars. Raw files and videos keep them in sidecars.
  It is off until you switch it on, and "Write into the chosen photos now"
  does it once. Only the XMP packet is rewritten; the picture is checked to
  be unchanged and the file keeps its times. See
  `docs/adr/0039-writing-details-into-photos.md`.
- **Details already in photos**: stars, keywords, captions, named people,
  creator and copyright that Lightroom, Windows Photos, Picasa or Photoshop
  wrote into photos are read when the library opens, for every photo that
  has no sidecar yet. See `docs/adr/0049-details-photos-say-of-themselves.md`.
- **Lightroom's edits**: exposure, contrast, highlights, shadows, whites,
  blacks, clarity, dehaze, saturation and vibrance, warmth, noise
  reduction, black and white, the colour bands, the point curve and an
  upright crop that Lightroom or Camera Raw left in a sidecar or photo are
  shown as near as this app's sliders go, until you edit the photo here.
  Lightroom's settings stay for Lightroom. See
  `docs/adr/0050-lightroom-edits.md`.
- **Search**: words plus filters, all of which must match:
  `beach #sunset @ada rating>=3 label:red is:fav camera:pixel year:2023`,
  `date:2023-05 after:2023-01-01 before:2024-01-01 in:holidays album:best`,
  `place:paris is:geotagged is:video -tag:private "exact phrase"`,
  `thing:dog text:bakery`.
- **Print**: Ctrl+P prints the photo in view, the chosen photos or all those
  shown, on A4 or Letter: one, two, four, nine or twenty to a page, or 4×6,
  5×7 and 8×10 inch prints, turned to fit and optionally cropped to fill.
  The pages open in your PDF viewer to print, or are saved as a PDF. See
  `docs/adr/0015-printing.md`.
- **Collages**: Tools › Make a collage… arranges the chosen photos (or all
  those shown) as a grid, a mosaic of their own shapes or a pile of tilted
  prints, at 3:2, 2:3, 4:3, square or 16:9, on white or black. The collage is
  saved as a new photo in the library's Collages folder. See
  `docs/adr/0016-collages.md`.
- **HDR merge**: Tools › Merge exposures (HDR) lines up two to nine
  photos of a bracket, taken by hand or on a tripod, and blends the best
  exposed parts of each into one 16-bit TIFF beside them, keeping the
  camera, date, place, tags and caption of the middle exposure. See
  `docs/adr/0057-bracketed-exposures-merged.md`.
- **Panoramas**: Tools › Stitch a panorama finds where two to sixteen
  photos overlap, in any order, lines them up on a cylinder, evens out
  their light and blends them without seams into a JPEG beside them, cut
  to the rectangle they all cover. Rows and columns both work. See
  `docs/adr/0058-panoramas-stitched.md`.
- **Slideshow videos**: Tools › Make a slideshow video… makes an MP4 of the
  chosen photos, with their edits, at 1080p, 720p, square or tall for
  phones, 3 to 8 seconds each, fading into each other and slowly zooming,
  with music under them if you choose some. It needs ffmpeg and is saved in
  the library's Slideshows folder. See `docs/adr/0059-slideshow-videos.md`.
- **Shared albums**: right-click an album › Share with family… shares it
  with people by email address as a folder of copies in your Google Drive,
  which they open in a browser or the Drive app, and may add photos to if
  you let them. Tools › Update shared albums sends new and changed photos,
  takes out those no longer in the album, and brings what family added
  into the library's Shared albums folder and the album. See
  `docs/adr/0060-shared-albums-and-synced-libraries.md`.
- **One library on several computers**: keep the library folder in
  OneDrive, Dropbox, iCloud Drive, Nextcloud, Syncthing or the like. When
  two computers change one photo's details or the albums at once, the copy
  Dropbox, Nextcloud, ownCloud or Syncthing keeps is merged in when the
  library opens, keeping the tags and people of both, and put in the bin.
- **Tools**: export copies (edited and resized JPEG, AVIF, PNG, lossless
  WebP or TIFF with an optional
  text watermark in a chosen corner, or the original file untouched, with
  names such as `{date}_{name}` or `Trip-{seq}`), web galleries (a folder
  with a page of thumbnails that open large with their captions, working
  offline or on any web host), uploading the same copies to a new Google
  Drive folder (see `docs/adr/0033-sharing.md`). Copies, but not
  originals, carry their creator, copyright, caption, tags, stars and date,
  and the place only if asked. Also contact sheets, geotagging from a GPX track
  with a camera clock offset, finding copies and look-alikes, naming places
  offline from GeoNames, and importing Picasa's stars, captions, albums and
  faces from `.picasa.ini` files.
- **Backup**: Tools › Backup copies the library to a folder on another disk,
  adding only what is new or changed. Every copy is read back and checked
  before it counts, nothing is deleted from the backup, and the earlier copy
  of a changed file is kept aside. Folders added to the library are backed
  up too, under `Other folders`. See `docs/adr/0025-verified-backup.md`.
- **Merge a Takeout**: the original wizard. Quick mode hashes; Deep mode also
  finds look-alikes. Review anything unsure, then import. A CSV report can be
  saved at any point, including before copying anything (the dry run). The
  Takeout can be a folder, a folder of `.zip` parts, or one zip, read in
  place.

## Keys

| Where | Keys |
| --- | --- |
| Grid and viewer | 0-5 stars, P pick, X reject, U unflag, 6-9 colour labels, F favourite, R and L turn; Ctrl+Z undo; Ctrl+Shift+Z or Ctrl+Y redo; F2 rename; Delete move to trash (asks first); Ctrl+P print |
| Grid | arrows, Home and End move; Shift extends; Ctrl or Cmd click toggles; Ctrl+A all; Esc none; Enter views; E edits |
| Viewer | Left, Right, Page Up and Page Down step; Z fit or 100%; + and - zoom; Space slideshow; C compare; N face boxes; E edit panel; Esc back |
| Video in the viewer | Space plays and pauses; M mutes; I and O mark where the part to keep starts and ends |
| Cropping | drag inside to move, an edge or corner to resize, outside to draw anew; Enter applies; Esc cancels |
| Merge review | K keep, I import, Right next |

## Google Drive

Google Photos cannot be read by new third-party apps any more, so photos come
from Google through Drive or Takeout. To use Drive, create an OAuth client of
type "Desktop app" in a Google Cloud project with the Drive API enabled, then
paste its client ID and secret into the Import tab. The app reads your Drive,
and can add files to it only through Tools › Upload to Google Drive, which
puts copies in a new folder, and through shared albums, whose folders it
makes, fills and tidies; it can change nothing else there. See
`docs/adr/0008-network-sources.md`, `docs/adr/0033-sharing.md` and
`docs/adr/0060-shared-albums-and-synced-libraries.md`.

## How the merge decides

Per incoming file, first match wins: duplicate inside the source, identical
bytes in the library, same EXIF second with matching shape and camera (only
when the pairing is one-to-one), otherwise import. Close look-alikes, bursts,
and copies that are clearly higher quality than your original go to review
and are never decided for you. Keeping a higher-quality copy adds it next to
your original. See `docs/adr/0001-judging-tiers.md`. When a copied JPEG has no
EXIF, its capture time, place and caption are written back from the Takeout
sidecar; see `docs/adr/0005-restore-metadata-and-ledger.md`.

## Where things are kept

- Per-photo metadata: `photo.jpg.xmp` beside the photo, in the standard XMP
  fields Lightroom, digiKam and darktable read. See
  `docs/adr/0006-metadata-in-xmp-sidecars.md`. Edits are kept there too, in
  this app's own `sin:` fields, which other programs leave alone.
- Albums and saved searches: `<library>/.original-sin/albums.json`.
- Photos whose details were written into them: the old and new hash of each,
  in the app's cache folder, so they are still known after the change.
- Look-alike hashes, faces found, what photos show, points for search by
  description, words read in photos, the face, naming, description and text
  models, map tiles, the place-name list and Drive downloads: the app's
  cache folder.

## Minimum system

- Ubuntu 26.04 or newer, or Windows 10 or newer.
- x86-64-v3 processor (AVX2, BMI2, FMA), for example AMD Ryzen 5000 or Intel Haswell and newer.
  Builds target it, and the app says so and exits on anything older.

## Speed

Measured on four cores with 12-megapixel JPEGs, a 20,000-photo library on
disk and 100,000 photos in memory (see `docs/adr/0017-speed-and-a-quieter-screen.md`
and `docs/adr/0061-speed-measured-again-and-shared-albums-proven.md`):

- A 12-megapixel photo is ready for the viewer about 0.1 s after it is
  opened, and the two either side are made ready meanwhile. Without a
  graphics card an edit redraws in about 0.04 s, 0.1 s with sharpening or
  straightening, and 0.1 to 0.2 s with clarity, dehazing or noise
  reduction.
- Thumbnails are made at about 200 a second from camera photos, 1,200 a
  second from small ones, and read back from the cache in 0.3 ms each.
  Once a library opens, those not yet made are made in spare time on half
  the cores, the photos on screen first: 20,000 small ones in about 35 s
  (see `docs/adr/0018-thumbnails-made-ahead.md`). The cache stays under a
  limit, 2 GB unless changed in Tools › Thumbnail cache, dropping
  thumbnails of photos no longer in the library first, then those least
  recently used.
- 20,000 photos open in 0.2 s; searching 100,000 takes 6 to 15 ms a key.
- Long work runs in the background while you carry on: reading the
  library again, saving, thumbnails, exports, searches, imports and Drive
  downloads. The status line at the bottom shows each one with how far it
  has got and a Stop button. Kinds that do not get in each other's way run
  side by side (see `docs/adr/0020-background-work-in-one-place.md`).
- With a graphics card, edits are drawn on it where it is faster. The
  first edit of each kind is timed both ways, and the faster way draws from
  then on. Photos of 16 bits a channel, from raw files, 10-bit HEIC and
  AVIF photos and deep PNG and TIFF files, are drawn there at their depth
  (see `docs/adr/0054-deep-photos-stay-deep.md`). `SIN_GPU=off` turns the card off; `SIN_GPU=any` lets software
  renderers draw too (see `docs/adr/0021-edits-drawn-on-the-graphics-card.md`).
- Nothing is redrawn while nothing changes, so an idle window uses no CPU.

## Before you run it

Back up your library first. Imports only add files and verify every copy by
hash, and edits only write sidecars (unless you ask for details to go into
the photos too), but the tool is young and Windows is
untested. All rights reserved; see `LICENSE`.

Map data © OpenStreetMap contributors. Place names © GeoNames, CC BY 4.0.
Faces are found with YuNet (MIT) and told apart with SFace (Apache-2.0), both
from the OpenCV model zoo. What photos show is named with PP-ResNet50
(Apache-2.0) from the OpenCV model zoo, using the ImageNet class names.
This project is not affiliated with Google, Picasa or FastStone. Google
Photos and Google Drive are trademarks of Google LLC.

## Layout

- `crates/sin-core`: pure judging and planning for the merge. No I/O.
- `crates/sin-engine`: scanning, hashing, verified copying, reports.
- `crates/sin-catalog`: the pure catalog: metadata, edit recipes, XMP,
  search, collections, events, albums, duplicates, GPX, map clustering, Picasa
  parsing.
- `crates/sin-gpu`: drawing edits on the graphics card with wgpu, from the
  same recipes as the CPU.
- `crates/sin-raw`: developing raw files: TIFF directories, lossless
  JPEG, Canon's, Nikon's and Sony's own formats, black and white levels,
  demosaicing, and the camera's colours, read from a DNG or fitted to
  the camera's JPEG.
- `crates/sin-library`: library files: opening, sidecars, thumbnails,
  fast scaled decoding and resizing, developing edits, watermarks, export, web galleries, contact sheets, devices, look-alike
  hashes, the face index, the index of what photos show, the words read in
  photos, print pages as
  PDF, collages, and moving, renaming and binning files.
- `crates/sin-faces`: finding faces and telling them apart, with the YuNet
  and SFace models run by tract, in Rust.
- `crates/sin-things`: naming what photos show, with the PP-ResNet50 model
  run by tract, and turning its classes into everyday words.
- `crates/sin-text`: reading the text in photos, with the PP-OCRv3 finder
  and CRNN reader run by tract, and splitting lines into words.
- `crates/sin-cloud`: the network: Google sign-in, Drive, map tiles, place
  names, the face, naming, description and text models.
- `crates/original-sin`: the egui app. State is a pure `step`; effects live
  in `shell/`. See `docs/adr/0007-library-app.md`.
- `packaging`: the icon, the Linux desktop file, and the Windows
  installer script. The `.deb` is described in the app's `Cargo.toml`.
- `proofs`: Lean 4 model, theorems, and generated test vectors.

## Checks

Needs Rust 1.95 or newer. Pull requests and main run clippy, tests and a
release build on Ubuntu 26.04, Windows 10 and Windows 11 class runners, plus format, minimum Rust version, coverage
that may not fall, unused dependencies, licences, Lean and a short fuzz on Linux. A `v*` tag adds
deep property tests, mutation testing and a long fuzz, then publishes the
binaries. Run the core checks locally:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd proofs && lake build && lake exe vectors | diff vectors.txt - && lake exe shares | diff shares.txt -
```

Behaviour is written as Gherkin in `features/` next to each crate. The Rust
judge, and the plan and merge of shared albums, replay every scenario Lean
generates, so model and code cannot drift silently. `ASSURANCE.md` says what is and is not covered.
