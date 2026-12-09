# 0029: Colour management

Status: accepted

## Context

Photos were shown, exported and printed with their numbers taken as
sRGB, whatever the file said. Most cameras save sRGB, but iPhones save
Display P3, many cameras can be set to Adobe RGB, and editors embed
whatever profile they worked in. Those photos looked dull and a little
off in the grid, the viewer, exports, prints and collages. Screens vary
too: many laptops and newer monitors show about Display P3, and sRGB
pictures sent to them as they are look too saturated.

Picasa ignored profiles; FastStone, Lightroom, digiKam and the system
viewers honour them. The app should too, without a C library, and
without slowing the grid.

## Decision

- Photos are turned into sRGB as they are decoded, by moxcms, a pure
  Rust colour engine already in the build through the `image` crate.
  The source is the ICC profile the file carries: JPEG, PNG, WebP and
  TIFF through their decoders, HEIC through zune-heic, raw files through
  their embedded JPEG. A file with no profile whose Exif says colour
  space uncalibrated and interoperability R03 is taken as Adobe RGB, as
  cameras set to Adobe RGB save it. Anything else is sRGB.
- A profile whose primaries are within 0.003 of sRGB's is left alone,
  so the many photos tagged sRGB cost nothing. Grey pictures, CMYK
  profiles and profiles that cannot be read are left as they were. 8 and
  16-bit pictures, with or without transparency, are turned, a band of
  64 rows at a time on every core.
- Everything downstream, from thumbnails and the viewer to edits on
  the processor or graphics card, faces, the naming and description
  models, exports, contact sheets, prints and collages, works from the
  sRGB pixels, so all of it gets the right colours with no change of
  its own. Exports are sRGB without a profile, which every program
  takes as sRGB.
- Thumbnails cached before this move to a new folder (`thumbnails`
  rather than `thumbs`) and the old folder is deleted the next time the
  cache is trimmed, so no thumbnail keeps the old colours.
- Tools › Screen colours sets what the screen shows: Standard (sRGB,
  the default), Wide (Display P3), or the screen's own ICC profile, from
  a file the screen's maker or a calibration made. Unless it is
  Standard, every picture of a photo is turned from sRGB into the
  screen's colours just before it becomes a texture, and the pictures
  already shown are made again. Map tiles and the app's own colours are
  left as they are. A profile that cannot be read says why and goes
  back to Standard. The choice is remembered.

## Consequences

- iPhone, Adobe RGB and other wide-gamut photos show with their real
  colours, deeper reds and greens than before, everywhere in the app
  and in what it makes.
- Colours outside sRGB are clipped to it. Photos are not kept in a
  wider space for editing, and exports cannot be saved in Display P3.
- The app cannot read the screen's profile from the system by itself:
  that needs calls into Windows or the display server that this
  project's no-unsafe rule keeps out. The user picks Wide or the
  profile file once. Without it, the app behaves as before on screen.
- The first time a library opens after this change, every thumbnail is
  made again in spare time.
- Decoding a photo with a non-sRGB profile takes a few milliseconds
  more for the colour turn.
