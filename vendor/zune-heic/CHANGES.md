# Changes to zune-heic

This is `zune-heic` 0.5.1 as published on crates.io, from commit
`1ce132fb337b66df1936fab9f5bb60f09ad99007` of
<https://github.com/etemesi254/zune-image>, kept here so that it can be mended.
Its authors and licences are unchanged: see the `LICENSE-*` files.

It is not the published version in these ways:

- `Cargo.toml` is written anew, without the examples, benchmarks and tests that
  need files the published package leaves out.

Damaged and hostile files are refused instead of stopping the program, running
for ever or taking all memory:

- Values read from the VPS, SPS, PPS and slice headers are held to the ranges
  H.265 gives them. Before, some led to reads outside tables and pictures.
- Quantiser changes and coefficients too large for a valid stream are refused
  or cut, so no sum of them overflows.
- A picture is sized by the SPS its own slice refers to, not by the first SPS
  in the file. PPSs go when the SPS they were checked against is replaced.
- Pictures of more than one slice segment are refused. Prediction and filters
  across slices were never finished, so such pictures came out wrong, and the
  filters ran over the whole picture again after each slice.
- A thread that decodes a row and panics no longer leaves the others waiting.
- The entry points of a slice are used only if the picture has a row for each.
- Box sizes and item offsets past 2^62 are refused. A box of nearly 2^64 bytes
  moved the reader backwards, for ever if it met the same box again.
- `HeifDecoder::set_max_pixels` limits the size of the picture as coded; the
  limits also hold for the alpha plane. The tiles of a picture may decode to
  four times its size and 2^26 samples more, together.
- A tile named many times is decoded once. Extents, references, transforms,
  parameter sets and the components of uncompressed pictures are counted, and
  the length of the Exif item is not trusted before it is read.
- Parameter sets are borrowed from the file, not copied for each tile.

What it decodes, it decodes to the same pixels as before, with one exception:
the colours are those of the SPS the picture uses, where the VUI of an SPS with
an id other than 0 went unread.

It comes from this folder, so `cargo deny` and `cargo audit` no longer match
advisories for zune-heic against it: look at <https://rustsec.org/advisories/>
and at newer versions by hand.
