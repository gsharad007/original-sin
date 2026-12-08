# 0015: Printing goes through a PDF the system's viewer prints

Status: accepted

## Context

Picasa and FastStone both print: full pages, several photos to a page,
standard print sizes such as 4×6 inches, with photos turned and cropped to
fill. Printing straight to a printer differs on every system (Windows' print
spooler, CUPS on Linux) and needs C libraries or system calls this app
otherwise avoids, and its own print dialog would have to repeat what every
system already offers: printer, copies, paper tray, colour.

## Decision

- Print (Tools, Ctrl+P) lays out the photo in the viewer, else the chosen
  photos in the order shown, else every photo shown, and makes **a PDF**:
  one JPEG per photo, drawn with its edits and turn at 300 dots an inch,
  written with the `pdf-writer` crate (MIT or Apache-2.0, from the typst
  project), which embeds JPEGs as they are.
- The PDF opens in the **system's PDF viewer**, which prints it with the
  system's own dialog. Save as PDF… keeps it in a chosen folder instead,
  never replacing a file there.
- Paper is A4 or Letter. Layouts are one, two, four, nine or twenty to a
  page, or prints of 4×6, 5×7 or 8×10 inches, upright or sideways,
  whichever fits more on the paper; a size larger than the paper shrinks to
  one a page. A 6 mm margin is kept clear, which most printers need, with
  4 mm between photos to cut along.
- Each photo turns a quarter when that suits its space better, and is shown
  whole and centred, or cropped from the middle to fill the space when the
  user asks. Small photos are not enlarged in the file; the viewer scales
  them.
- Pages made to print are kept in the app's cache folder and removed after
  a day. Videos are not printed. A photo that cannot be read leaves its
  space blank, and the message says how many.

## Consequences

- Printing works the same on Windows and Linux, with every printer the
  system knows, and with no printing code in the app.
- A system with no PDF viewer cannot print from the app; the message says
  the pages could not be opened, and where they are.
- There are no captions, borders or custom sizes on prints yet.
