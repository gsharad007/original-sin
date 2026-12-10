# 0038: The user can take back a model's wrong guess

Status: accepted

## Context

Two models on this computer guess for the user. One names what photos
show (ADR 0013), and is wrong about one photo in five. The other groups
faces that look alike (ADR 0011), and now and then puts someone else in a
group. Until now a wrong word could only be ignored. A wrong face was named
along with the rest of its group and had to be removed from each photo
afterwards. Google Photos, Apple Photos and Lightroom all let the user put
such guesses right.

## Decision

- In the details panel, each word a photo shows is a chip with a cross.
  The cross takes the word off every chosen photo that has it. The photo
  stays known to the model, so it is not looked at again and the word
  does not come back.
- While a group of faces is on show, "Not this person" takes the faces on
  the chosen photos out of the group. It is in the bar above the group and
  in a photo's right-click menu. A face taken out is marked apart in the
  face index and is never offered in a group again. It can still be named
  in the viewer by clicking it. A group left with no faces goes away.
- Both are guesses, not what the user says about a photo, so they stay in
  the app's cache with the rest of the models' findings and never go into
  the sidecars. The cache is shared by every library, keyed by content, so
  a correction follows a photo that is moved or opened elsewhere. Saves
  go through the same writer thread as sidecars, one after another, so an
  older copy never lands after a newer one.
- Both are undone and redone like any other change. Undoing a face taken
  out puts it back and gathers the groups again.
- A search running in the background started from the index as it was. When
  it finishes, what it found is merged in without undoing corrections made
  meanwhile: known photos keep their words, and faces taken out stay out.
  The merged index is then saved again over the search's copy.
- The face index marks a face taken out with a `!` after its field. An
  older version of the app cannot read such a line and searches that photo
  again, which costs time but loses nothing else.

## Consequences

- A wrong word disappears from the photo, its search and the Things counts
  at once, and stays gone after a restart.
- A group can be cleaned before it is named, so naming it names only the
  right person.
- Clearing the app's cache brings the wrong words and faces back, with
  everything else the models found.
- A face taken out of a group is not grouped with anyone. Faces of a
  second person mixed into a group have to be named one at a time in the
  viewer, or left unnamed.
- The index changes, the undo and redo, the merge after a search, the
  cache saves (including a failing one) and both controls are tested,
  driven through messages and the accessibility tree.
