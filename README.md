# Original Sin

Merge a Google Photos Takeout into your photo library without ever replacing
an original.

The rule is one line: originals always win. A Takeout file is copied only when
nothing in your library already is that photo. Nothing is deleted, moved or
overwritten, and the Takeout stays read-only.

## Use it

```bash
cargo run --release -p original-sin
```

1. Pick your library folder and the extracted Takeout folder.
2. Scan. Quick mode hashes; Deep mode also finds look-alikes.
3. Look at what it wants to import and at anything it is unsure about.
4. Press Import. A CSV report can be saved at any point, including before
   copying anything (that is the dry run).

Keys on the review screen: K keep, I import, Right for next.

The Takeout can be a folder, a folder of `.zip` parts, or one zip. Zips are read
in place; nothing is extracted. Scan results are cached so a second run is fast.

## How it decides

Per Takeout file, first match wins: duplicate inside the Takeout, identical
bytes in the library, same EXIF second with matching shape and camera (only
when the pairing is one-to-one), otherwise import. Close look-alikes (Deep
mode finds resized and recompressed copies, and honours rotation), bursts, and
Takeout copies that are clearly higher quality than your original go to review
and are never decided for you. Keeping a higher-quality copy adds it next to
your original; the original is never replaced. See `docs/adr/0001-judging-tiers.md`.

When a copied JPEG has no EXIF, its capture time, place and caption are written
back from the Takeout sidecar. See `docs/adr/0005-restore-metadata-and-ledger.md`.

## Minimum system

- Ubuntu 26.04 or newer, or Windows 10 or newer.
- x86-64-v3 processor (AVX2, BMI2, FMA), for example AMD Ryzen 5000 or Intel Haswell and newer.
  Builds target it, and the app says so and exits on anything older.

## Before you run it

Back up your library first. The tool only adds files and verifies every copy by
hash, but it is young, and Windows is untested. All rights reserved; see `LICENSE`.

This project is not affiliated with Google. Google Photos is a trademark of
Google LLC.

## Layout

- `crates/sin-core`: pure judging and planning. No I/O.
- `crates/sin-engine`: scanning, hashing, verified copying, reports.
- `crates/original-sin`: the egui app. State is a pure `update`; effects live in `shell.rs`.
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
cd proofs && lake build && lake exe vectors | diff vectors.txt -
```

Behaviour is written as Gherkin in `features/` next to each crate. The Rust
judge replays every scenario Lean generates, so model and code cannot drift
silently. `ASSURANCE.md` says what is and is not covered.
