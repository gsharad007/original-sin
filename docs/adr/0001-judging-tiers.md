# 0001: Judge Takeout files in tiers, never auto-decide doubt

Status: accepted

## Context

Google Takeout files differ from the originals: re-encoded, renamed,
reshuffled into album folders, sometimes duplicated. Plain hash dedup misses
all of that. Wrongly skipping a unique photo loses it; wrongly importing a
duplicate only costs disk space. The costs are not symmetric.

## Decision

Each Takeout file gets one verdict, from the first tier that applies:

1. Identical copy inside the Takeout: `Redundant`, the timeline copy wins.
2. Same content hash as a library file: `Covered`, exact.
3. Same EXIF wall-clock second, compatible aspect ratio, compatible camera:
   `Covered`, moment. Only when exactly one library photo and exactly one
   Takeout photo claim each other. Anything else is `Review`.
   If the Takeout copy is clearly richer than that original (at least 25
   percent more pixels, or the same pixels at twice the bytes), the pair goes
   to `Review` as `Richer` instead, so a better copy is never silently dropped
   and an original is never replaced.
4. Perceptual hash within 6 bits of a library photo (deep scans only):
   always `Review`, never automatic.
5. Otherwise `Import`.

EXIF time is wall-clock without a zone and Takeout sidecar time is UTC.
They are different types and never compared.

## Consequences

Bursts and edited copies land in review instead of silently disappearing.
The rule set is small enough to model in Lean (ADR 0003).
