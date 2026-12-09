# 0024: Installers for Windows and Linux, and a check that only tells

Status: accepted

## Context

Releases were a zip on Windows and a tarball on Linux, holding the bare
program. Nothing put the app in the Start menu or the desktop's app list,
told the system it opens photos, or let it be uninstalled cleanly. Nobody
heard when a new version came out.

## Decision

- Windows: an Inno Setup installer, `packaging/windows/original-sin.iss`,
  built by the release workflow.
  - It installs for the current user without an administrator, unless the
    user chooses everyone.
  - It adds a Start menu entry, an optional desktop icon, and an optional
    "Browse with Original Sin" on folders' right-click menu.
  - Each photo type the app reads gets "Open with Original Sin", and the
    app appears in Settings > Default apps. It never makes itself the
    default: Windows leaves that to the user, and taking it over would be
    rude.
  - It uninstalls cleanly from Settings > Apps, keys included. The app's
    settings and caches are left, so a reinstall keeps them.
  - The program has its icon and the name "Original Sin" built in, which
    Windows shows in "Open with".
- Linux: a `.deb`, built with cargo-deb from metadata in the app's
  `Cargo.toml`. It installs the program, the desktop entry and the icons,
  so file managers offer it for photos. The tarball stays, now with the
  desktop entry and icon in it.
- File names come from the version in `Cargo.toml`. The release workflow
  can be run by hand with "packages only", which builds the packages
  without the long tests, to check them on a branch.
- Update check: once as the window opens, the app asks GitHub for the
  newest release. When it is newer, the top bar says "Version X is out",
  and clicking opens the release page. Nothing is downloaded or
  installed by itself.
  - Clicking the app's name shows its version and a switch to turn the
    check off. The choice is saved.
  - Only a page of this project's releases can be opened: the address is
    built from the tag, which must be letters, digits, dots and dashes.
  - Pre-releases are not counted, and a failed check says nothing.

## Consequences

- Neither installer is signed. Windows SmartScreen warns about an
  unknown publisher until enough people have run it, and some companies
  block unsigned programs. Signing needs a code-signing certificate in
  the owner's name. Once there is one, the release workflow can sign the
  program and the installer with `signtool`, the certificate kept as a
  repository secret.
- The installer script is checked only by building it in the release
  workflow on Windows; its file associations have not been tried by hand.
  The `.deb` was built and its contents and desktop entry checked on
  Linux.
- The update check sends GitHub an ordinary request, so GitHub sees the
  computer's IP address and the app's version in the user agent. No
  photos or personal details are sent.
- macOS gets no package, as the project does not support it.
