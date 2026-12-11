# 0047: Labels from the description model

Status: accepted

## Context

Things lists what the naming model sees (ADR 0013): a thousand ImageNet
kinds of thing, gathered under plain words. ImageNet has no person
class, no birthdays, sunsets or fireworks, and no screenshots or
receipts, though those are what people look for in their own photos.
The CLIP points kept for search by description (ADR 0026) can be
weighed against descriptions CLIP was never trained to sort into. Faces
found by the face finder (ADR 0011) already say where people are.

## Decision

- Each photo's point is weighed against 91 descriptions of what photos
  commonly show ("a photo of a garden.", "a screenshot of a phone."),
  the way CLIP chooses between captions: likenesses scaled by 100, the
  sharpness the model learnt, made into chances that add up to one. A
  label is given when the descriptions it gathers hold more than half
  the chance. Most descriptions are only there to be weighed against,
  so a garden goes to the garden rather than to the nearest label.
- The labels are baby, birthday, sunset (sunrises too), wedding,
  christmas, fireworks, night, snow, screenshot and document (receipts
  and scanned pages too). Where the naming model gives the same word,
  the photo has it once.
- "people" is not a label: on the portraits on hand, all of famous
  people whom the model knows by name, the generic "a photo of a man."
  and "a photo of a woman." scored below "a photo of a bird.". A photo is
  "people" when the face finder found a face in it instead.
- The descriptions' points come from the text half of the model and are
  kept in the app, beside the code, with a fingerprint of the
  descriptions. A test fails at once when the descriptions change
  without the file being written again, and, with the model, which CI
  downloads, checks that the kept points are the model's. No text model
  runs at startup.
- Labels are worked out as points are made: when the model looks at
  photos and when the library opens. On 100,000 points, opening took
  0.14 s more in a release build, in the background.
- A label taken off a photo stays off, like any word from the naming
  model: the cache keeps the words taken off each photo, whichever gave
  them, and undo puts them back.

## Consequences

- Things gains birthdays, sunsets, screenshots and the rest once the
  model has looked at the photos (Tools › Learn to search by
  description), and "people" once faces were found. Search finds them by
  those words.
- On the 16 real photos on hand (portraits, an astronaut, a footballer,
  fruit, a baboon, a butterfly, an aerial view, a building) and three
  made colour gradients, no label was given. Pictures made for the
  purpose, a printed page and a receipt,
  were documents; three of five screenshots of the app were screenshots,
  the two missed being mostly a grid of photos and a thin strip of the
  window; a drawn sunset was a sunset.
- There were no real photos of babies, birthdays, weddings, Christmas,
  fireworks, night or snow on hand: how often those labels are missed
  or wrong was not measured. A wrong one comes off with the cross
  beside it, for good.
