# 0016: Collages are new photos saved in the library

Status: accepted

## Context

Picasa's collages (a grid, a mosaic, a photo pile and others, with a
background colour and spacing) were one of its best-loved features, and
FastStone has a similar "photo collage" tool. A collage is made from
photos already in the library, and the result is a picture people share,
print and keep with the rest. Originals must not change.

## Decision

- Tools › Make a collage… uses the chosen photos in the order shown, or
  every photo shown when fewer than two are chosen, up to 100. Videos are
  left out. Each photo is drawn with its edits and turn.
- Three styles:
  - **Grid**: rows of spaces, the photos shared out among the rows as
    evenly as they go (a row with one fewer has wider spaces), with as many
    rows as keeps the spaces nearest a photo's 4:3. Each photo is cropped
    from the middle to fill its space.
  - **Mosaic**: rows of photos at their own shapes, each row as tall as
    its photos need to fill the width, with the number of rows chosen so
    the rows together fill the height best. Photos are cropped only a
    little.
  - **Pile**: photos in white borders, each a fifth larger than its
    grid space, nudged off centre and tilted up to 12° either way, with a
    soft shadow, later ones on top. The nudges and tilts come from each
    photo's place in the pile, not chance, so the same photos always make
    the same pile.
- Shapes are 3:2, 2:3, 4:3, square and 16:9, 3000 pixels on the long side
  (10 inches at 300 dots an inch). The background is white or black; grids
  and mosaics have 20-pixel gaps around and between the photos unless the
  user turns them off.
- The collage is saved as a JPEG in a **Collages** folder in the library,
  named `Collage.jpg`, `Collage (2).jpg` and so on, never replacing a file.
  It joins the catalog straight away, with no rescan, and the focus moves
  to it, so it can be tagged, edited, printed or shared like any photo.
- A dialog sketches the layout with the real photos' shapes before the
  collage is made, and the work runs as a job that can be stopped. Photos
  that cannot be read are left out; with none left there is no collage.

## Consequences

- Collages are ordinary photos: search, albums, export and printing work on
  them with no extra code, and they are backed up with the library.
- Photos cannot be dragged into other places, swapped or zoomed within a
  collage yet, and there are no captions, frames other than the pile's, or
  Picasa's "contact sheet" or "multiple exposure" styles; contact sheets
  are a separate tool already.
- A collage has no date taken, so it sorts by when it was made.
