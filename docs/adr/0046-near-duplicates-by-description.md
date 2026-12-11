# 0046: Near-duplicates from the description model

Status: accepted

## Context

"Copies and look-alikes" grouped identical files and photos whose 64-bit
difference hashes are close (ADR 0007). That hash survives resizing,
recompression and rotation, but not a crop, a step to one side or a
change of light: the same scene shot twice is missed, though that is
most of what a person culls. The CLIP points kept for search by
description (ADR 0026) place photos of the same scene close together
whatever the framing.

## Decision

- Two photos are near-duplicates when the cosine of their points is at
  least 0.92. On ten real photos on hand, copies cropped by a tenth or
  darkened came out at 0.92 or more for all ten, mostly above 0.95;
  lightened, for all but the smallest picture; shifted by a sixth or
  turned over, for eight of the ten. Different photos, portraits of
  people among them, came out at 0.80 or below. Copies cropped to half
  the picture, made grey or a quarter the size fall either side.
- Only photos taken soon after each other are compared: each photo with
  those taken up to 15 minutes later, at most the next 50. A scene shot
  again is shot in that time, and the comparison stays quick: on 100,000
  photos each with 50 others in its window, the worst case, the pass
  took 0.36 s in a release build, comparing points as whole numbers.
- Videos, virtual copies and files stacked together (a raw file and its
  JPEG, a Live Photo's video) are not compared; photos with the same
  content are already grouped as identical.
- The pairs found join the copies and look-alikes, each group joined
  pair by pair. They are found the first time that collection is shown
  after the library opens or the model looks at more photos, and are
  kept by content, so moving or binning photos does not stale them.
- Only photos the model has already looked at (Tools › Learn to search by
  description) are compared. When none has been, finding copies and
  look-alikes says so.

## Consequences

- A scene shot twice, a crop exported beside its original and an edited
  copy saved as a new file are grouped with their originals.
- Two shots that differ in what matters, a blink or a smile, are grouped
  too; the person chooses which to keep, as with bursts.
- Undated photos are not compared, and neither are two shots of one scene
  taken more than 15 minutes apart.
- The threshold was set on a handful of photos and altered copies of
  them, not on a labelled set of real near-duplicates.
