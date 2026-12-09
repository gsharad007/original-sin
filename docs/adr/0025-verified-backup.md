# 0025: A verified backup that only adds

Status: accepted

## Context

The library's photos are the originals, and this app never changes them
(ADR 0006 keeps edits and metadata in sidecars). One disk is still one
disk. Picasa had a backup tool, and people expect a photo manager to
have one. A plain copy is not enough. A copy that was never read back
may be bad. A sync that mirrors deletions spreads a mistake to the
backup. A sync that overwrites changed files lets a photo damaged in
the library replace a good copy.

## Decision

- Tools › Backup › Back up to a folder… picks a folder, usually on
  another disk, and backs up there. Each library remembers its own
  folder, so two libraries never share one by mistake. "Back up now"
  runs it again.
- Every file in the library goes to the same place in the backup:
  photos, videos, sidecars and the library's `.original-sin` folder of
  albums and saved searches.
- A file is skipped when the backup already holds one of the same size
  and time, within two seconds, because FAT disks keep times to two
  seconds. Otherwise it is copied.
- Each copy is written under a temporary name, hashed as it is written,
  flushed to the disk, then read back and compared by BLAKE3 hash with
  what was read from the library. Only then is it given its real name
  and the library file's time. A copy that fails the check is removed
  and named in the report.
- Nothing is ever deleted from the backup. A file removed from the
  library stays backed up.
- When a file changed, the backup's earlier copy is first moved to
  `.original-sin-backup/replaced/<when>/` in the backup, then the new one
  is copied. If the copy fails, the earlier one is moved back.
- "Check every copy, then back up" also reads every copy already in the
  backup and compares its hash with the library's file. A copy that went
  bad is set aside the same way and copied again.
- The backup folder must exist and must be outside the library and not
  hold it, so a backup never copies itself. A missing folder is refused
  rather than made, so a disk that is not plugged in does not get a new
  empty folder in its place.
- It runs as a background task with progress, can be stopped, and blocks
  other work that moves files while it runs. Afterwards it says how many
  files were added, replaced and already there, and names up to five that
  failed. The menu shows the folder and the last day the backup finished
  with nothing failed and nothing stopped.

## Consequences

- The backup only grows. Photos deleted on purpose stay in it, and so do
  the earlier copies of changed files. Clearing them out is left to the
  user, in the file manager.
- Files are compared by size and time, not by hash, unless the deep
  check is chosen. A file changed in place without its size or time
  changing is not noticed by a normal backup. The deep check finds it,
  reading everything on both sides.
- Renaming or moving a photo in the library makes a second copy in the
  backup under the new name.
- The backup is plain folders and files, readable without this app.
- There is no schedule. A backup runs only when asked.
