# 0008: Network access goes through one transport, and only where it must

Status: accepted

## Context

Users want photos off phones, cameras and Google, a map of where photos were
taken, and town names. Google Photos itself cannot be read by a new
third-party app: since March 2025 its Library API only returns media the app
created, and the Picker API needs the user to choose items in Google's page.
Google Drive and Takeout still give full access.

## Decision

- All HTTP goes through `sin_cloud::http::Transport`. The real one uses
  ureq with rustls; tests use scripted fakes, so no test touches the network.
- Phones and cameras are not a network source: any mounted volume with a
  `DCIM` folder is offered, including phones over MTP through GVFS on Linux.
- Google sign-in uses the desktop loopback flow with PKCE and asks only for
  read-only Drive access. The user supplies their own OAuth client ID; none
  is bundled. Tokens are kept in memory for the session only.
- Drive downloads go to a staging folder in the cache, keep the folder
  structure, are checked against Drive's MD5, and never overwrite. The
  staging folder then goes through the normal import.
- Map tiles default to OpenStreetMap's tile server, identify the app in the
  User-Agent, are cached on disk per server, and are only fetched for what is
  on screen. The server can be changed. The attribution is always drawn.
- Town names come from the GeoNames `cities5000` dump (CC BY 4.0), downloaded
  once on request and searched offline. No photo location leaves the
  computer.

## Consequences

- Without network access everything but Drive, new tiles and the first
  gazetteer download still works.
- Users must create a Google Cloud OAuth client to use Drive. The client ID
  and secret are saved in the app's settings file in plain text, which Google
  allows for desktop clients but which is still worth knowing.
- Heavy map use should point at a tile server that allows it; OpenStreetMap's
  own servers are for light use.
- Windows does not give phones on MTP a drive letter, so there a phone has to
  be copied with Explorer first, or connected as a mass-storage device.
