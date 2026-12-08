# 0003: Lean model proves the policy, vectors tie it to the Rust code

Status: accepted

## Context

"Originals always win" is the one promise the tool must never break. Tests
sample behaviour; they do not prove it.

## Decision

`proofs/` holds a Lean 4 model of the judging function. Proven there:
an item with an identical original is never copied (also after review),
absolution is idempotent, no library original is claimed by two Takeout
photos at the moment tier, and a richer verdict always waits for a decision
and always names a strictly smaller original. `lake exe vectors` runs the model over 3000
seeded scenarios and writes `proofs/vectors.txt`. `sin-core/tests/lean_vectors.rs`
replays every scenario against the Rust `judge` and requires identical
verdicts. CI regenerates the file and fails on any diff.

## Consequences

The proofs cover the model, not the Rust source. The vectors close that gap
empirically. The model includes the 10 permille aspect tolerance (with its
boundary values 10 and 11 in the generator), camera compatibility, the richer
rule at the pixel level (two scale levels) and one-to-one moment claiming. It
leaves out the byte-size half of the richer rule, path ranking and the import
ledger aliases; Gherkin scenarios and property tests cover those.
