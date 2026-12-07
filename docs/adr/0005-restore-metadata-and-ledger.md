# 0005: Restore what Google stripped, and remember it

Status: accepted

## Context

Takeout JPEGs often arrive without the capture time, place or caption that the
sidecar JSON still holds. Writing them back makes the library closer to the
original, but it changes the file's bytes, so the Takeout hash no longer
matches the library copy and a second run would import it again.

## Decision

Only a JPEG with no EXIF fields at all is rewritten, and only by adding EXIF
(time as UTC with an explicit +00:00 offset, GPS, description). A file that
already has EXIF is copied byte for byte, because a rewrite could drop tags the
writer does not know. The pixels are decoded before and after and must be
identical, or the plain copy is used. The file modification time is always
restored from the sidecar. When bytes changed, `.original-sin/imported.tsv` in
the library records `result hash <TAB> source hash`. At scan time a library file
whose hash is in the ledger counts as holding that source hash, so the Takeout
file is covered exactly. Deleting the library file removes the cover.

## Consequences

The ledger is the one file the tool adds to the library besides imported photos.
Windows creation time, PNG, HEIC and video metadata are not restored.
