# 0055: Lens profiles from the lensfun database already installed

Status: accepted

## Context

ADR 0043 added lens corrections set by eye: distortion, dark corners and
colour fringes, each a dial. Most lenses have been measured already.
lensfun's database holds about 1,300 lens listings, each with the lens's
distortion, lateral chromatic aberration (colour fringes) and vignetting
measured at several focal lengths and apertures. darktable, RawTherapee,
digiKam and GIMP all use it.

This app is not open source (`LICENSE`). lensfun's library is under the
LGPL 3.0 and its database under Creative Commons Attribution-ShareAlike
3.0. Shipping the database with the app would make the app's copy an
adaptation shared under the share-alike terms, and linking the library
would bring the LGPL's relinking duties to every installer. Neither suits
a closed app, and neither is needed: the models are published formulas,
and the database is already on the computers of most people who would
want it.

## Decision

- The database is read where another program put it, never shipped. On
  Linux that is the system's copy (`/usr/share/lensfun/version_1`, the
  `liblensfun-data` packages) or lensfun's updates; on Windows darktable's
  copy under Program Files, each installed RawTherapee version's, or
  lensfun's updates in the user's local application data. As lensfun does,
  the newest whole copy (by its `timestamp.txt`) is read, then the user's
  own folder of additions. `SIN_LENSFUN` names other folders to read
  instead. The files are read once, on the worker that first asks, in
  about 0.13 s for the whole database.
- lensfun's library is not used. Its three models are written here from
  their published formulas: distortion as `poly3`, `poly5` or `ptlens`,
  fringes as `linear` or `poly3`, vignetting as `pa`. Their conventions
  follow lensfun's documentation and source, read for this purpose: radii
  measured so that one is half the shorter side of the sensor the lens was
  measured on, scaled through the diagonal when the photo's camera has
  another crop factor; vignetting measured to the corner; each model
  mapping a point of the corrected picture to the camera's.
- A photo's lens is found as lensfun finds it: every word of the lens name
  the camera wrote must be in the listing's (split into digits,
  punctuation and other runs; a lone "f" left out), on a mount the camera
  takes, measured on a sensor no more than 4 % larger than the camera's;
  the best score wins. A lens measured on two sensor sizes is listed twice,
  and the camera's crop factor chooses between them. A compact camera that
  names no lens gets the lens of its own mount. Between measured focal
  lengths the distortion and fringes follow lensfun's Hermite spline, and
  vignetting is weighted from the measurements nearest in focal length,
  aperture and focus distance, as lensfun weights it.
- **Use lens profile** in the lens panel looks up every chosen photo on a
  worker and sets each its own profile in one step that undo takes back.
  The profile's numbers, worked out for that photo's focal length,
  aperture and camera, are kept in the recipe and its sidecar
  (`sin:LensProfile`), so the photo draws the same without the database.
  The profile is undone first, beneath the dials, which still add to it.
  **Remove profile** takes it off.
- A profile belongs to one photo, as a crop does: presets and pasted edits
  leave each photo's own profile as it was.

## Consequences

- On five real lenses (Canon EF-S 10-22mm at 11 mm between two measured
  focal lengths, Canon EF 16-35mm on an APS-C body, Sony E 50mm on a
  portrait photo, Nikon 16-35mm, Canon EF 24-105mm on full frame), at five
  points of each picture, this app matched lensfun 0.3.4's own library: the
  same lens chosen, positions within 0.044 pixels, colour fringes within
  0.0005 pixels and the corners' lightening within 0.07 %. The remainder
  is lensfun measuring from pixel centres. The tests use a made-up
  database, not lensfun's.
- Without darktable, RawTherapee or the lensfun packages, the button says
  that no profiles are installed and where they come from.
- The lens is read from the standard EXIF lens name, by the same reader as
  the camera details panel. Cameras that write it only in their maker
  notes, as some older bodies do, and files whose details that reader
  cannot open, get no profile unless the camera has a built-in lens.
- The Windows folders follow where those installers put the database;
  they were not tried on Windows.
- Lenses lensfun lists as fisheyes are corrected only for their
  distortion, fringes and vignetting, not turned into rectilinear
  pictures. lensfun's per-lens crop and the lens centre's offset are not
  read.
- The camera's own corrections written into raw files, and those in DNG
  files (ADR 0032), are still not used.
- A profile makes a recipe draw on the CPU, as the other lens corrections
  do (ADR 0021).
