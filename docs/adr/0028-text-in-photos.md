# 0028: Text in photos, read on this computer

Status: accepted

## Context

People remember photos by the writing in them: the name over a shop, a
street sign, a race number, a menu or a whiteboard. Searching by words
finds only file names, tags, captions and what the naming and
description models see (ADR 0013, ADR 0026), and neither model reads.
Google Photos and Apple Photos find photos by the text in them. This
app promises that no photo leaves the computer, so the reading has to
happen here.

The models must be openly licensed, come from a host the app already
trusts, run on a laptop processor in plain Rust, and be small.

## Decision

- Two models from the OpenCV model zoo (Apache-2.0), pinned at the same
  commit as the face and naming models and kept only if their size and
  SHA-256 match: DB from PP-OCRv3, which finds lines of text (2.4 MB),
  and CRNN, which reads a word as lower-case letters and digits
  (34 MB). They come down together the first time Tools › Read text in
  photos runs, and are run by tract, like the face and naming models.
- Each photo is decoded at 1280 pixels on its longer side, turned upright
  by its orientation. The finder looks at it fitted into 640 by 640 and
  marks how likely each spot is text. Spots above 0.3 are joined into
  patches; a patch of at least 12 spots that averages 0.6 or more is a
  line, grown back from the core the finder marks by its area times 1.5
  over its edge, as the finder was taught, and cut from the 1280-pixel
  picture. The 40 largest lines at least 8 pixels high are read.
- The reader has no space, so each line is split into words first. Its
  ink is told from its background by Otsu's threshold, the ink being the
  side with fewer spots, so light writing on dark works as well as dark
  on light. Rows inked almost all the way across are rules or frames and
  are left out. A gap with no ink as wide as a quarter of the text's
  height splits two words.
- Each word is stretched to 100 by 32 grey pixels, as the reader was
  taught, and read greedily: the likeliest letter at each step, repeats
  and blanks dropped. A word is kept if it has at least two letters and
  the reader is 60% sure of them on average. Each word is kept once per
  photo.
- The words are kept by content hash in `writing.tsv` in the app's
  cache, so a moved or renamed photo is not read again, and running the
  tool again reads only new photos. Videos are not read.
- The words join what a plain search looks through, and `text:word`
  (also `says:` and `reads:`) finds photos with a word read in them that
  contains it. The info panel shows "Reads" and the words.

## Consequences

- The download is 37 MB, asked for only when the tool is chosen.
- Reading takes about a quarter of a second per photo per core, mostly
  the finder; photos with much writing take longer. 50,000 photos are
  about 26 minutes on eight cores, as a background task with progress
  that can be stopped.
- Only straight, roughly level writing in the Latin alphabet is read,
  without accents or punctuation. Steeply slanted, curved, vertical or
  handwritten text is mostly missed, and small print in a wide photo
  falls under the finder's resolution. What is read is for finding
  photos, not a transcript: a word may come out wrong or split in two,
  which is why `text:` matches part of a word.
- The words stay in the cache and are never written to sidecars or
  photos.
- CI downloads both models, so the tests that run them run on every
  push: a photo with a sign reading "FRESH BREAD / BAKERY 1987" reads
  exactly those four words, a photo of two men in suits reads at most
  two, and the app's read and keep path is run end to end.
