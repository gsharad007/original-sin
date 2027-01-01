# Changelog

Notable changes, newest first, in the form of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/). `scripts/changelog.py draft` lists the
commits since the last release; a person sorts them into the sections below, and
`scripts/release.sh` dates the Unreleased section as the new version.

## [Unreleased]

## [0.1.0] - 2027-01-01

### Added

- A photo library manager: browse, rate, tag, caption, map and search photos, with XMP sidecars
  beside the originals and imports from phones, cameras, Google Drive and Google Takeout that only
  add what the library lacks.
- Non-destructive editing at 16 bits a channel, on the graphics card where it is faster: crop,
  straighten, tone, curves, white balance, colour by hue, denoise, clarity, dehaze, lens profiles,
  healing, local areas, red-eye, presets and virtual copies.
- Raw development of DNG, CR2, NEF and ARW files; HEIC, AVIF and HDR photos shown in their real
  colours; videos played, trimmed, dated and placed.
- Faces, things, descriptions and text in photos found on this computer, and search by each.
- Events, trips, highlights, near-duplicates, culling help and sorting through photos one at a time.
- Printing, collages, panoramas, merged exposures, slideshow videos, growing-up videos and split
  scans of prints.
- Sharing as AVIF, WebP, TIFF or a web gallery, uploads to Drive, shared family albums with sync
  conflicts merged, verified backups, and geotags from Google's location history.
- Installers for Windows and Linux and an update check.
- A Lean model of the import judge and of shared-album planning, with test vectors the Rust code
  must reproduce.
- The checks of the coding standards, run alike by `scripts/verify.sh` and CI.
