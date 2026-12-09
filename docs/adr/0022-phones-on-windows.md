# 0022: Phones and cameras on Windows are copied through the Windows shell

Status: accepted

## Context

The Import tab finds a device by looking for a `DCIM` folder on a mounted
volume. On Linux, the desktop mounts phones and cameras as folders, through
GVFS, so that works. On Windows, Android phones and iPhones connect over MTP,
and cameras on a USB cable often use PTP. Neither gets a drive letter, so
the app could not see them. Only memory cards in a reader worked.

Windows reaches such devices through its Portable Devices API and through
the shell (Explorer's This PC). Both are COM interfaces. From Rust they
would need `unsafe` code, which the workspace forbids.

## Decision

- A PowerShell script asks the Windows shell for the devices. PowerShell
  comes with every Windows since 7, and drives the shell's COM objects
  safely. The app starts it with no window, and passes the script encoded,
  so nothing in it needs quoting.
- Finding: under This PC, each device that is not a drive with a letter is
  searched one level deep, a storage or card, for a `DCIM` folder. A device
  with photos on two cards shows twice, named "Canon – SD" and "Canon – CF".
- Copying: the script lists every file under `DCIM` with its size. The app
  decides what to copy, and the script copies each file with the shell into
  a staging folder in the cache (`phones/<device>`). It waits for each copy
  to arrive at its full size and unlocked, and answers for each file.
  Folders are found by the names the shell shows, and files by their real
  names, since the shell may hide extensions.
- Only new files are copied:
  - A file already in the staging folder at its size is not copied again.
  - A half-copied file is copied again.
  - After an import from the staging folder goes in cleanly, with nothing
    failed or left out, the copies are deleted and remembered as size and
    path in `phones/<device>.imported`. The next import copies only what
    is new.
  - An import that did not all go in keeps the copies, so nothing is lost.
- The staging folder then becomes the import source. Phones are judged by
  the same originals-win merge as everything else, and nothing on the
  device is ever changed.
- Copying is a task in the status line, "Copying from a phone or camera",
  with a count and a Stop button. Stopping does not count the files left
  as failed, and does not go on to the import. The Import tab says how it
  went, with up to five failures, and "Nothing new on Pixel 8." when there
  is nothing to copy.
- Paths from a device are made safe before use: no `..`, no empty or dot
  names, and no characters Windows refuses in a name.

## Consequences

- Nothing here has been tried with a real phone or camera on Windows.
  - A pretend device tests finding, naming, copying once, half copies,
    failures, a device going away part way, stopping, and forgetting after
    import.
  - On Windows, one test runs the real scripts through the real shell
    against a folder laid out like a phone. It finds the device and copies a
    photo. It runs only on Windows CI.
  - What MTP does differently from a folder is untested, for example
    progress dialogs the shell shows anyway, or a locked phone listing
    nothing.
- PowerShell takes about a second to start, so looking for devices on the
  Import tab takes that long on Windows. It happens in the background.
- Copying goes one file at a time through the shell, so it is slower than
  copying from a card. A phone has to be unlocked, and set to file transfer
  where it asks.
- CI runs on pull requests and on pushes to main. It can now also be run
  by hand, so a branch can be checked on Windows before a pull request.
