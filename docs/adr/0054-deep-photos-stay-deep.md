# 0054: Deep photos stay deep from HEIC files and on the graphics card

Status: accepted; PQ and HLG photos are brought down to an ordinary
screen's range since ADR 0056

## Context

ADR 0041 made edits work at 16 bits a channel, with two gaps it named:
10-bit HEIC photos, from cameras and some Android phones, were decoded to
8 bits, and the graphics card was sent every photo at 8 bits, so the
preview of a deep photo drawn there had only 8 bits behind it. Pushing
the shadows of such a photo showed bands in the viewer that its export
did not have. The fallback HEIC decoder also ignored the colours the file
declared.

## Decision

- HEIC pictures coded deeper than 8 bits are decoded by heic-rs at 16
  bits a channel (with alpha where there is one), and turned into sRGB
  from the profile the file declares on the picture or its tiles, else
  from its H.273 code points. 8-bit HEIC photos still go through
  zune-heic, which matches libheif exactly.
- A photo of 16 bits a channel goes onto the card at that depth. Where
  the card can blend 16-bit levels (`Rgba16Unorm`, an optional feature
  that Vulkan and DirectX 12 drivers usually offer) its levels go up as they are. Elsewhere they
  go up as plain numbers (`Rgba16Uint`) and one pass on the card turns
  them into half floats (`Rgba16Float`), which keep 11 bits or more,
  more than any 10-bit photo has. Either way the CPU does nothing per
  pixel beyond the one pass it already made to add an alpha channel.
  8-bit photos go up at 8 bits as before.
- The develop shader already blended and toned at full precision, so it
  is unchanged.
- A deep photo takes twice the card's memory. The photos kept on the
  card are now limited to 768 MB past the one in view, as well as to
  three, so a few large raw files cannot fill a card that shares the
  computer's memory.

## Consequences

- A dark 16-bit ramp brightened by about one and a half stops shows 92
  levels drawn on the card, against 33 when it went up at 8 bits; the
  same on both kinds of card. Nine recipes drawn by the card on a deep
  photo match the CPU's within a quarter of a level on average and 4 at
  most.
- The 10-bit HEIC fixture keeps 84 levels where 8 bits keep 62, and
  stays within half an 8-bit step of the same decoder's 8-bit output. It
  differs from libheif's 16-bit output by at most 2.3 % (mean 0.8 %),
  exactly as much as the decoder's 8-bit output does: the difference is
  heic-rs's, not the depth's.
- A HEIC file whose code points say PQ or HLG is turned with those
  transfer functions, without tone mapping, as AVIF files already were;
  showing high-dynamic-range photos well is work of its own.
- Tested on Mesa's software renderer, which offers the exact format, and
  with the half-float path forced; not on a real graphics card.
