# 0060: Albums shared with family, and one library on several computers

Status: accepted

## Context

Two things were asked for: sharing albums with family, so they can look at
them and add photos of their own, and keeping the library in step across
the household's computers.

The app has no server of its own and should not need one. Google Drive is
already the cloud it talks to: it imports from Drive and uploads copies
into a new Drive folder (ADR 0033), signed in under Import with the
`drive.readonly` and `drive.file` scopes. A Drive folder can be shared with
people by address, and they can open it in any browser or in the Drive app
on their phone, with nothing to install.

Everything the app says about photos is kept in the library folder:
sidecars beside the photos (ADR 0006), and the albums, the added folders
and the list of what was imported under `.original-sin`. Thumbnails and
what the models found are caches kept elsewhere, made again when missing.
So a library folder kept in step by a sync service (OneDrive, Dropbox,
Google Drive for desktop, iCloud Drive, Nextcloud, Syncthing) is already
the same library on each computer, and a sync engine of the app's own
would only repeat what those services do. What they do badly is a file
changed on two computers at once: they keep both, one of them renamed as a
"conflicted copy", and the app would never read that copy.

## Decision

### Shared albums

- **Sharing.** Right-click an album › Share with family… asks for email
  addresses and whether they may add photos of their own. The album gets a
  folder of its name in the user's Drive, made by the app, shared through
  Drive's permissions with each address, to look at or, if they may add,
  to add to. Google emails each person a link. Each address is shared with
  once; the addresses told are kept. Sharing again with more people adds
  them.
- **Updating.** Tools › Update shared albums brings every shared album up
  to date, and sharing an album does so for it:
  - photos new to the album are sent as copies made as the export settings
    say (size, format, watermark, details in copies), named after the
    photo; videos are sent as they are;
  - a photo whose edits, turn, details or the copy settings changed since
    it was sent has its copy replaced. What a copy would be made of is kept
    as a hash of it (BLAKE3 of the photo's edits, turn, name, details and
    the settings), so an unchanged photo is never sent again;
  - copies of photos taken out of the album are put in Drive's bin, where
    they stay for 30 days; a copy someone took out of the folder is sent
    again, as the album still holds it;
  - any other photo or video in the folder, or below it, was put there by
    family. It is downloaded into the library's `Shared albums/<album>`
    folder, checked against Drive's size and MD5, added to the album and
    noted, so it is never fetched again or sent back. The library's watch
    then shows it (ADR 0027).
- **The record** is `.original-sin/shared.json`, beside the albums: for each
  shared album its Drive folder, the people and those told, whether they
  may add, the id and hash of each copy sent, and each file received with
  where it was saved. Any computer with the library can therefore update
  the shared albums.
- **Stopping.** Right-click › Stop keeping it shared forgets the record; the
  Drive folder stays, shared as it is, until removed in Drive. An album
  deleted from the library is left as it is in Drive.
- **Work.** The sign-in is Google Drive's under Import, as for uploads.
  Updating runs in the background, counting photos sent, and can be
  stopped. Opening another library stops it, and its answer is only taken
  by the library it was asked for. What could not be done (a photo that
  could not be read, a person Drive would not share with) is told, and
  the rest is still done and kept.

### One library on several computers

- The library folder may be kept in any sync service. Each time a library
  is opened, before it is read, the app looks through it and the folders
  added to it, leaving out hidden folders other than its own, for conflict
  copies as Dropbox, Nextcloud and ownCloud name them
  (`name (… conflicted copy …).ext`) and as Syncthing does
  (`name.sync-conflict-….ext`). Only copies of sidecars (`.xmp`) and of the
  app's own records (`albums.json`, `shared.json`, `folders.txt`,
  `imported.tsv`) are merged.
- Each copy is merged into the file it copies, the newer of the two by
  time changed taking precedence:
  - a sidecar keeps the newer one's stars, flag, label, caption, place,
    turn, date, edits, creator and copyright, with the tags of both and
    every person named in either;
  - the albums keep every photo of both, and a saved search both have keeps
    the newer one's words;
  - the shared albums keep every person, copy sent and file received of
    both. Where both name a different copy of one photo, as when each
    computer sent one, the newer record's is kept and the other's is put
    in the bin at the next update, never fetched as a photo family added
    (ADR 0061);
  - the added folders and the list of what was imported keep every line of
    both.
- The merged file is written in place (to a new file, then renamed over),
  and the copy is put in the system's bin. A copy whose file is gone takes
  its name. The notice says how many files were merged, and which copies
  could not be.
- Conflict copies of photos and videos are not touched: they show as two
  photos, for the user to keep one.

## Consequences

- Family need nothing but a Google account: the album is a Drive folder.
  Only copies leave the computer, never the originals or the library's
  records, and only when asked.
- Updating is on demand, not on a timer, and runs one way at a time for
  each file: changes family make to a copy in Drive (renaming, editing) are
  not brought back, a photo they added and later removed stays in the
  library, and comments are not seen. Changing what someone may do, or no
  longer sharing with them, is done in Drive. If the Drive folder itself is
  deleted, updating fails for that album until it is no longer kept shared
  and is shared again.
- The update was tested against a Drive that answers from a script:
  making the folder, sharing it with one new person but not again with one
  already told, binning a copy whose photo left the album, sending a new
  photo and taking in one family added. It was not run against the real
  Drive from the computer it was written on.
- Looking for conflict copies walks the library's folders each time it is
  opened: in a library of 20,000 photos (22,001 files) it took about 35 ms,
  beside about 200 ms to open the library with its scans cached, in a
  release build on four cores.
- Conflict copies are recognised by name only. OneDrive (`name-COMPUTER.ext`),
  iCloud Drive (`name 2.ext`) and Google Drive for desktop name theirs in
  ways that cannot be told apart from a user's own files, so they are not
  merged; nor are changes two computers make to one file that the service
  merges or overwrites by itself. Merging is by whole values: two
  computers that both change a caption keep the newer caption.
