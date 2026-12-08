# 0014: Events are found from the times photos were taken, and only listed

Status: accepted

## Context

iPhoto's Events and Google Photos' trips and memories group a day out, a
party or a holiday without being asked. Picasa grouped by folder, which
works only when folders were made per occasion; a phone's camera roll or a
Takeout lands as one folder per month or year.

## Decision

- An **event** is a run of photos in which no two in a row are more than
  **8 hours** apart (iPhoto's longest automatic gap), with **at least 5
  photos**. Fewer photos is a moment, not an event, and would bury the list.
- The time is the photo's own: the user's correction, else the camera's
  clock, else the universal time the metadata gives. A photo known only by
  its file date is left out, since copying files resets those.
- Events are worked out afresh from the catalog each time it changes, never
  stored. Fixing a camera's clock or importing more photos regroups them,
  and there is nothing to keep in step or to go stale.
- The sidebar lists them under **Events**, newest first under their years,
  each as its days and the town most of its placed photos were named in
  (`30 Jun – 1 Jul · Nice   48`). Clicking one shows its photos: those
  taken from its first second to its last.
- An event is not an album and changes no file. To keep one, choose all
  its photos (Ctrl+A) and add them to an album.

## Consequences

- A library imported from a phone or a Takeout becomes browsable by
  occasion without any work.
- A trip with photos every day is split at each night longer than 8 hours,
  so it shows as one event a day. Joining days by place (a trip away from
  home) would need home to be known; it is left for later.
- Two parties on one evening less than 8 hours apart are one event.
- Photos from cameras whose clocks disagree are grouped by their clocks as
  they are; fixing a clock (Tools › Fix dates) regroups them.
