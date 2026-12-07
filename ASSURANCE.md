# Assurance

Level: careful personal tool. Not audited. Pull requests and main run the fast checks; a release tag runs the deep tier. None of the workflows has run on GitHub yet.

## Guaranteed by construction

- The Takeout root and library root are different types. Only the library
  root can be a copy target.
- Copies use create-new, so an existing file can never be overwritten.
  Every copy is re-hashed after writing; a failed copy removes only its own partial file.
- Nothing in the code path deletes or renames a user file.

## Proven in Lean (model of the judge)

- An item with an identical original is never copied.
- Running the import twice imports nothing the second time.
- At the moment tier, one library photo is claimed by at most one Takeout photo.
- A richer verdict waits for a decision and always names a strictly smaller original.

## Checked by tests

- Gherkin scenarios for judging, planning, sidecars, roots and UI flow.
- Property tests on hashing, shapes and plans.
- 3000 Lean-generated vectors replayed against the Rust judge (aspect tolerance
  boundaries, camera compatibility, richer rule at pixel level).
- Property tests that parsers (sidecar JSON, EXIF text, hashes, sidecar names,
  archive paths) never panic and round-trip their own output.
- Mutation testing of `sin-core` with cargo-mutants: 210 mutants, every viable
  one is caught (three loop mutants end in timeouts). Run on every release tag.
- Mutation testing of `sin-engine`: 252 mutants. The first pass missed 48; after
  adding unit and integration tests and replacing constant arithmetic with
  literals, a full rerun left 2 in `restore.rs`, which a targeted rerun of that
  file then caught (73 caught, 6 unviable, 0 missed). That last rerun hit a
  kernel out-of-memory kill of one process, so treat it as strong but not clean.
  Equivalent mutants were removed by rewriting code, not by exclusions.
- Two cargo-fuzz targets (a zipped Takeout, and a loose photo plus sidecar, each
  followed by a full import). A 150 second run of each found one real bug, a
  panic in the EXIF writer crate on valid JPEG data, now replaced by an own
  header-only splice with a regression fixture. Pull requests run a 30 second smoke of each; a release tag runs 20 minutes each.
- Zip reading, metadata restoration, the import ledger and the scan cache are
  exercised against real files in `crates/sin-engine/tests`.
- Headless view tests with egui_kittest, plus a manual run of the real binary.

## Coverage

Line coverage is 94.4% (`coverage-baseline`). CI fails if it falls, and fails
if it rises until the baseline is raised, so gains are kept. The native file
dialogs and the folder opener are the main untested code.

## Not covered

- The proofs cover the Lean model, not the Rust source. The model leaves out
  the byte-size half of the richer rule, path ranking and ledger aliases.
- Minimum system is Ubuntu 26.04, Windows 10 and x86-64-v3. Local runs use a
  different Linux; the 26.04 and Windows runners are only exercised in CI.
- Windows runtime is untested here; CI lints, builds and tests it.
- Metadata is restored only into JPEGs that have no EXIF. Files with EXIF, PNG,
  HEIC and videos keep their bytes and only get the modification time back.
  Windows creation time is not set.
- The scan cache trusts size and modification time (and the CRC for zip
  entries). A file edited without changing either is read stale.
- Look-alike matching is a 64-bit difference hash: it handles resizing,
  recompression and rotation, not crops or heavy edits.
- Fuzzing was short (a few minutes in total). No Kani: its model checker
  downloads from GitHub, which this environment blocks.
