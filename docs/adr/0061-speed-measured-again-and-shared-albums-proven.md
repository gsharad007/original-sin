# 0061: Speed measured again, and shared albums proven in Lean

Status: accepted

## Context

ADR 0017 measured the app's speed when it did far less. Since then it has
gained 16-bit edits, raw development, noise reduction, clarity, dehazing,
lens corrections, faces, descriptions, text in photos, quality checks,
shared albums and merging of sync conflicts. A pass was due over the same
hot paths, measured the same way: release builds on four cores, built for
x86-64-v3 as the app ships, a library of 20,000 small JPEGs on disk, 200
12-megapixel camera JPEGs, and 100,000 photos made in memory for the
screens.

ADR 0003 tied a Lean model of the import judge to the Rust by proofs and
generated test vectors. The newest logic that could quietly lose or
duplicate photos is the plan that keeps a shared album in step with its
Drive folder (ADR 0060), and the merge of two copies of its record that a
sync service kept.

## Decision

### Measured

What was already quick, and stays so:

- Opening the 20,000 photos: 0.19 s with their scans cached, 0.4 s with
  none but the files in the system's memory; ADR 0060's search for
  conflict copies adds about 35 ms. The process peaked at 80 MB over
  three opens.
- Thumbnails from 12-megapixel JPEGs: 17.7 ms each on one thread, 198 a
  second on four (ADR 0017: 19 ms, 196 a second).
- Decoding a 12-megapixel JPEG: 39 ms; at the 3840 pixels the viewer
  keeps, read and fitted: 63 ms.
- Exporting with tone and sharpening, on four cores: 59 ms a photo at
  2048 pixels as JPEG, 51 ms as PNG, 52 ms as WebP; 193 ms at full size.
- The screens, with 100,000 photos in memory: a search 6 to 15 ms a key
  (ADR 0017: 3 to 14 ms), a collection shown in 3 to 6 ms and the
  look-alikes in 36 ms; rating all of them 0.16 s and undoing it 0.13 s
  (0.11 and 0.10 s), as each photo's entry has grown to 712 bytes with
  what is now known of it; a frame of the grid 0.5 ms on average, 1.5 ms
  with all of them chosen, and of the map 4.6 ms.

What was slow was the edit preview on the CPU, which draws whatever the
graphics card cannot, and everything when there is no card. Each change
redraws the photo at 2560 pixels from a copy kept at 3840:

| Edit | Before | After |
| --- | --- | --- |
| Tone and colour | 51 ms | 42 ms |
| With sharpening | 124 ms | 104 ms |
| With straightening | 180 ms | 121 ms |
| With noise reduction | 634 ms | 211 ms |
| With clarity | 253 ms | 110 ms |
| With dehazing | 279 ms | 145 ms |
| All of them | 1.24 s | 0.52 s |

The whole photo with all of them, as an export makes it: 3.7 s before,
1.4 s after. The runs vary by about a tenth.

Where the time went, found with `perf`:

- The guided filter behind noise reduction, clarity and dehazing averaged
  columns by transposing each plane twice, which read memory out of order:
  39% of noise reduction. Columns are now summed a row at a time, in bands
  worked in parallel. The row pass keeps eight rows' running sums side by
  side, so that each sum need not wait on the last. A guide's mean and
  variance are worked out once for every plane filtered along it.
- Every redraw counted the picture's levels on one thread, though only the
  automatic fixes use them. They are counted only for those, in parallel.
- The blur behind sharpening read each tap through a bounds check. It now
  sums whole rows, which the compiler vectorises.
- Straightening looked every pixel up through the full mapping. A picture
  only turned and cropped maps evenly, so its rows are stepped, and the
  pixels are read straight from the buffer. A test holds the stepped
  pixels to those looked up one by one.

One thing that looked slow was not the app's: a first open of the 20,000
photos took 62 s, and once 153 s. Both came just after this sandbox's
virtual machine had started, when its disk fetches every file for the
first time from elsewhere, at a few megabytes a second; the search for
conflict copies took 26 s then rather than 35 ms. Read again, the same
files open in under half a second.

Rounding and fused multiply-adds showed up as library calls in a profile
too; that benchmark had been built outside the workspace without its
`target-cpu`, and the app as shipped uses the instructions.

### Proven

The Lean model now has shared albums (`proofs/OriginalSin/Shares.lean`):
the record of copies sent, files received and stale copies; the plan of
what to send, put in the bin and fetch; and the merge of two records. It
proves (`ShareProofs.lean`):

- a photo that came from the folder is never sent back to it;
- only files in the folder are put in the bin, and only our own copies;
- nothing is both fetched and put in the bin;
- in a record whose copies are told apart by photo and by id, a copy that
  is as it would be made now is neither sent again nor put in the bin;
- after a merge, every copy either record named as sent or stale is
  still one of the two, none is both, so none is fetched as a photo
  someone else added.

Proving the last showed a gap in the Rust. When two computers each sent a
new copy of a changed photo and a sync service kept both records, the
merge kept one copy and forgot the other; the next update would have
fetched that one back into the library as a photo family added. The other
copy is now stale, to be put in the bin, and a copy the record still names
is never stale.

`lake exe shares` writes 2,000 scenarios to `proofs/shares.txt`: two
records, an album and a folder, with the plan before and after the merge
and the merged record. `crates/sin-catalog/tests/lean_shares.rs` replays
them through `Share::plan` and `Shares::merge`, and CI regenerates the
file and compares, as for the judge. Before the fix 1,640 of them
differed.

## Consequences

- With no graphics card, or for the tools the card does not draw, editing
  with every detail tool on still redraws in about half a second; noise
  reduction alone in about a fifth. Drawing a smaller picture while a
  slider moves would hide it, but is not done.
- `levels` still counts on the CPU for the automatic fixes when the card
  draws, from a 512-pixel copy, which is quick.
- The measurements come from this sandbox, whose disk is slow the first
  time anything is read after it starts, so no number here says how fast
  a cold disk is. A first open on a slow or network disk is bound by the
  disk.
- The share model leaves out who is told, the people, the folder and the
  Drive calls themselves; the vectors tie model and code only on the
  small records they draw, up to four photos and three received files.
- The generator, once moved into `OriginalSin/Gen.lean`, is shared by
  both vector programs; the judge's vectors are unchanged.
