# 0048: Red eyes found automatically

Status: accepted

## Context

Red-eye is fixed by clicking each red pupil (ADR 0009): a fix is a spot
on the camera picture, and only pixels much redder than they are green
or blue inside it change. A group photo taken with a flash can have a
dozen red pupils. Picasa, FastStone and phone galleries find them with
one press. The face finder (ADR 0011) ships inside the app and marks
the middle of each eye.

## Decision

- Taking up the red-eye brush on a photo with no red-eye fixes yet looks
  for red eyes in the background, and the panel's Find red eyes button
  looks again. Videos are skipped.
- The photo is decoded at 2048 pixels on its long side, so a pupil in a
  group photo is still a few pixels across, and turned as the user
  turned it, so the faces stand up for the face finder.
- Round each eye the face finder marks, out to a fifth of the distance
  between the eyes, a pixel is red when its red is at least 1.8 times
  its green and its blue and above both by at least 60 levels of 255.
  Red pixels that touch are gathered into patches, and the patch nearest
  the mark is the pupil when it has at least 3 pixels, is at most a
  fifth of the eye distance across (a pupil opened wide is about 8 mm,
  the eyes about 63 mm apart), fills at least 45% of its box and is no
  more than twice as long as it is wide. When more than half the pixels
  round an eye are red, the light is red, not the pupil. Eyes less than
  16 pixels apart are too small to look into.
- Each pupil becomes the same fix a click makes, placed back on the
  camera picture, with a circle 1.4 times as wide as the pupil, since
  the fix fades out over its outer part and a pupil's rim is only partly
  red. What is found is added in one step, which undo takes back whole;
  a pupil whose middle a fix already covers is not added again.
- The brush stays in hand, and the notice says how many were fixed and
  asks for clicks on any others, or says none were found.

## Consequences

- One press, or just choosing the tool, fixes the red eyes the face
  finder can see. Faces it misses (in profile, small, partly hidden)
  still need clicks, as before.
- On the four portraits on hand (five faces, ten eyes), taken without
  red-eye, nothing was found. The redder corners of real eyes came to 25
  to 50 levels above green and blue, against the 60 needed; the dark
  red-brown shadow by the lashes in warm light came to twice as red as
  green, so the excess, not the ratio, keeps it out. Red light, big red
  things, red lines and faces too small are tested not to be found.
- Red pupils painted on those portraits, with the flash's white glint,
  were all found, within 0.03 of the eye distance of where they were
  painted, and the fixes covered them. A pupil painted a little beside
  the mark was found there.
- No real photos with red-eye were on hand: how often real red pupils
  are missed was not measured. A missed one is fixed with a click; wrong
  fixes are taken back with undo, or all at once with the panel's Undo
  all.
