# 0004: Read zipped Takeouts in place

Status: accepted

## Context

A Takeout is often tens of gigabytes of zips. Extracting first doubles the
disk use and adds a step.

## Decision

The Takeout can be a folder, a folder holding zips, or one zip. A zip entry is
addressed by the virtual path `<zip name>/<entry path>`, so every part of the
engine that names a Takeout file keeps working on paths. `source.rs` turns that
path back into a file or an archive entry. Scanning streams each entry through
the hasher and keeps a photo in memory only while its metadata is read.
Previews and copies read the one entry they need. Sidecars are matched by
their folder inside the zip, so a photo and its JSON can sit in different parts
of the export.

## Consequences

No extra disk space and no extraction step. Every zip worker thread opens its
own handle. Encrypted or unsupported entries show up as unreadable files, not
as a failed scan.
