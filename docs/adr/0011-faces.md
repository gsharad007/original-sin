# 0011: Faces are found and told apart on this computer

Status: accepted

## Context

Picasa's most-used feature after the timeline was its people view: it found
faces, gathered the ones that looked alike, and let you name a whole pile at
once. Cloud services do the same by uploading photos. This app must not send
photos anywhere, so the models have to run locally. The licence allowlist
rules out most face models (many are research-only or trained under terms
that forbid commercial use), and linking OpenCV or ONNX Runtime means C++
and a much harder build on Windows.

## Decision

- Models run in **tract** (MIT or Apache-2.0), a pure-Rust ONNX runtime.
- Faces are found by **YuNet** (2023mar, MIT, by Shiqi Yu), 233 kB, which
  ships inside the app with its licence beside it in
  `crates/sin-faces/models/`. Each photo is decoded upright at 1600 pixels on
  its long side and fitted into YuNet's 640 by 640 input. Places scoring at
  least 0.9 are kept, and of boxes that overlap by more than 30%, only the
  surest.
- Faces are told apart by **SFace** (2021dec, Apache-2.0) from OpenCV's
  model zoo. The 8-bit version uses operators tract cannot run, so the 39 MB
  full-precision file is used. It is not shipped: the first search downloads
  it from one pinned commit of the model zoo on GitHub and checks its size
  and SHA-256 before keeping it in the cache. That is the only request face
  search makes. If the download fails, faces are still found and outlined
  but not grouped, and the next search tries again and redoes those photos.
- Each face is turned and scaled so its eyes, nose and mouth corners land
  on the five standard points of a 112 by 112 picture, then described by
  128 numbers. Two faces whose descriptions point the same way are alike.
- What a search found is kept in the cache, by each photo's content hash, so
  a photo is searched once however it is moved or renamed. Descriptions are
  stored as one signed byte per number.
- Unnamed faces are gathered greedily: each joins the group whose average it
  is most like, if that likeness is at least 0.45, else starts its own.
  That is stricter than the model authors' 0.363, so a group rarely mixes
  two people; the cost is that one person can be split across groups. Only
  groups of two or more are shown. A group at least 0.4 like the average of
  someone already named is offered as them.
- Naming writes the standard face regions (MWG) into each photo's sidecar,
  exactly as picking a face in the viewer and typing a name does, so
  digiKam and Lightroom read the names and areas. Areas are fractions of the
  photo as decoded upright, before any turn or crop made here; boxes are
  moved through those when drawn. A found face counts as named when a named
  region's centre lies in it, its centre lies in that region, and neither is
  more than two and a half times the other's size.

## Consequences

- Finding and naming faces works offline after one 39 MB download. No photo,
  face or description leaves the computer.
- Like every face recogniser, SFace learnt from large collections of photos
  of people. It is less sure of children, faces turned well away, small or
  blurred faces, and people who were rare in those collections. Groups are
  suggestions: nothing is named until the user names it, and naming a
  group can be undone in one step.
- A wrong face is taken out of a group before naming it, and a group of
  strangers is hidden by taking all its faces out (ADR 0038).
- Faces under about 40 pixels across at the working size are outlined but
  not described, so they are never grouped.
- Videos are searched on one frame, the one their thumbnail shows, a
  second in (the first, for shorter clips), taken by ffmpeg at the same
  working size. Their faces are grouped and named like photos' faces, and
  the names go into the video's sidecar. A face that comes into a video
  only later is not found: searching more frames would find it, but its
  box would belong to a frame the user never sees beside it. Videos are
  skipped, and tried again next time, where ffmpeg is missing.
- The YuNet licence travels with the app. SFace's Apache-2.0 licence covers
  a file the user's own copy downloads; it is not redistributed by builds.
